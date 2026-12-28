use super::extract;
use crate::models::entities::{
    nhs_dmd_amp_trade_family, nhs_dmd_ampp_relationship, nhs_dmd_barcode, nhs_dmd_import,
    nhs_dmd_supplementary_release, nhs_dmd_trade_family, nhs_dmd_trade_family_group,
};
use chrono::{NaiveDate, Utc};
use quick_xml::Reader;
use quick_xml::events::Event;
use regex::Regex;
use sea_orm::prelude::Date;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection, DatabaseTransaction,
    DbBackend, EntityTrait, QueryFilter, QuerySelect, Set, Statement, TransactionTrait,
};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Instant;
use tokio::sync::mpsc;

#[derive(Clone, Copy, Debug)]
pub enum ImportStage {
    Extract,
    Count,
    ParseAmpp,
    ParseSupplementary,
    ParseGtin,
    Persist,
    Commit,
    Activity,
    Finalise,
}

impl ImportStage {
    pub fn from_phase(phase: &str) -> Self {
        match phase {
            "extract" => Self::Extract,
            "count" => Self::Count,
            "parse_ampp" => Self::ParseAmpp,
            "parse_supplementary" => Self::ParseSupplementary,
            "parse_gtin" => Self::ParseGtin,
            "persist" => Self::Persist,
            "commit" => Self::Commit,
            "activity" => Self::Activity,
            _ => Self::Finalise,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Extract => "extract",
            Self::Count => "count",
            Self::ParseAmpp => "parse_ampp",
            Self::ParseSupplementary => "parse_supplementary",
            Self::ParseGtin => "parse_gtin",
            Self::Persist => "persist",
            Self::Commit => "commit",
            Self::Activity => "activity",
            Self::Finalise => "finalise",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ImportFailureCategory {
    ArchiveInvalid,
    XmlInvalid,
    RecordInvalid,
    Storage,
    Database,
    Timeout,
    Cancelled,
    Panicked,
    Inactive,
    ActivityUnreported,
    Stale,
}

impl ImportFailureCategory {
    pub fn name(self) -> &'static str {
        match self {
            Self::ArchiveInvalid => "archive_invalid",
            Self::XmlInvalid => "xml_invalid",
            Self::RecordInvalid => "record_invalid",
            Self::Storage => "storage",
            Self::Database => "database",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::Panicked => "panicked",
            Self::Inactive => "inactive",
            Self::ActivityUnreported => "activity_unreported",
            Self::Stale => "stale",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Self::ArchiveInvalid => "Choose a ZIP release archive no larger than 500 MB.",
            Self::XmlInvalid => "The release archive could not be read. Upload the release again.",
            Self::RecordInvalid => {
                "The release contents did not match the expected catalogue structure."
            }
            Self::Storage => "Archive storage is unavailable. Upload the release again.",
            Self::Database => "The catalogue database is unavailable. Upload the release again.",
            Self::Timeout => "The import stopped making progress. Upload the release again.",
            Self::Cancelled => "The import was interrupted. Upload the release again.",
            Self::Panicked => "The import worker failed unexpectedly. Upload the release again.",
            Self::Inactive => "Import is no longer active",
            Self::ActivityUnreported => "Import activity could not be reported",
            Self::Stale => "The import stopped making progress. Upload the release again.",
        }
    }
}

#[derive(Debug)]
pub struct ImportFailure {
    pub stage: ImportStage,
    pub category: ImportFailureCategory,
    summary: Option<&'static str>,
}

impl ImportFailure {
    pub fn new(stage: ImportStage, category: ImportFailureCategory) -> Self {
        Self {
            stage,
            category,
            summary: None,
        }
    }

    pub fn with_summary(
        stage: ImportStage,
        category: ImportFailureCategory,
        summary: &'static str,
    ) -> Self {
        Self {
            stage,
            category,
            summary: Some(summary),
        }
    }

    pub fn summary(&self) -> &'static str {
        self.summary.unwrap_or_else(|| self.category.summary())
    }
}

impl std::fmt::Display for ImportFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.summary())
    }
}

impl std::error::Error for ImportFailure {}

fn categorize(text: &str) -> ImportFailure {
    let (stage, category) = match text {
        "Import is no longer active" => (ImportStage::Finalise, ImportFailureCategory::Inactive),
        "Import activity could not be reported" => (
            ImportStage::Activity,
            ImportFailureCategory::ActivityUnreported,
        ),
        "Import worker panicked" => (ImportStage::Activity, ImportFailureCategory::Panicked),
        "Import worker was cancelled" => (ImportStage::Activity, ImportFailureCategory::Cancelled),
        "Nested AMPP record in release XML" => {
            (ImportStage::ParseAmpp, ImportFailureCategory::RecordInvalid)
        }
        "Nested AMPP record in GTIN XML" | "Nested GTINDATA record in GTIN XML" => {
            (ImportStage::ParseGtin, ImportFailureCategory::RecordInvalid)
        }
        _ if text.starts_with("No GTIN XML or ZIP") => {
            (ImportStage::Extract, ImportFailureCategory::ArchiveInvalid)
        }
        _ if text.contains("parse failed") || text.contains("XML") => {
            (ImportStage::Finalise, ImportFailureCategory::XmlInvalid)
        }
        _ if text.contains("database")
            || text.contains("pool")
            || text.contains("statement")
            || text.contains("connection") =>
        {
            (ImportStage::Persist, ImportFailureCategory::Database)
        }
        _ if text.contains("timed out") => (ImportStage::Finalise, ImportFailureCategory::Timeout),
        _ => (ImportStage::Extract, ImportFailureCategory::Storage),
    };
    ImportFailure {
        stage,
        category,
        summary: None,
    }
}

impl From<String> for ImportFailure {
    fn from(text: String) -> Self {
        categorize(&text)
    }
}

impl From<&str> for ImportFailure {
    fn from(text: &str) -> Self {
        categorize(text)
    }
}

impl ImportFailure {
    /// Maps a DbErr to the database category at an explicit stage so no
    /// implicit conversion can mislabel a failures stage.
    pub fn database(stage: ImportStage) -> impl Fn(sea_orm::DbErr) -> Self {
        move |_| Self::new(stage, ImportFailureCategory::Database)
    }
}

const PROGRESS_BATCH: i32 = 250;
const INSERT_BATCH: usize = 1000;
static TRAILING_PARENS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*\([^)]*\)\z").expect("valid trailing parentheses expression"));

struct ImportPhaseTimer {
    run_id: i64,
    phase: &'static str,
    started: Instant,
    succeeded: bool,
}

impl ImportPhaseTimer {
    fn new(run_id: i64, phase: &'static str) -> Self {
        Self {
            run_id,
            phase,
            started: Instant::now(),
            succeeded: false,
        }
    }

    fn complete(mut self) {
        self.succeeded = true;
    }
}

impl Drop for ImportPhaseTimer {
    fn drop(&mut self) {
        let duration_ms = self.started.elapsed().as_secs_f64() * 1000.0;
        let outcome = if self.succeeded { "success" } else { "failure" };
        tracing::info!(
            medtracker.import.run_id = self.run_id,
            medtracker.import.phase = self.phase,
            medtracker.duration_ms = duration_ms,
            medtracker.outcome = outcome,
            event.name = "medtracker.import.timing",
            "nhs_dmd_import_timing"
        );
    }
}

#[derive(Default, Clone)]
pub(crate) struct Counts {
    pub processed: i32,
    pub ampp_total: i32,
    pub gtin_total: i32,
    pub created: i32,
    pub updated: i32,
    pub unchanged: i32,
    pub skipped_expired: i32,
    pub skipped_missing_name: i32,
    pub skipped_invalid: i32,
}

impl Counts {
    fn total(&self) -> i32 {
        self.ampp_total + self.gtin_total
    }
    fn imported(&self) -> i32 {
        self.created + self.updated
    }
    fn skipped(&self) -> i32 {
        self.skipped_expired + self.skipped_missing_name + self.skipped_invalid
    }
}

struct AmppName {
    name: String,
    amp_code: Option<String>,
}

enum GtinParsed {
    SkipExpired,
    SkipMissingName,
    SkipInvalid,
    Record {
        gtin: String,
        code: String,
        amp_code: Option<String>,
        display: String,
        vmp_name: Option<String>,
    },
}

pub(crate) fn normalize_gtin(value: &str) -> String {
    value.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn glob_paths(dir: &Path, pattern: &str) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut matches: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| extract::wildcard_match(pattern, name))
        })
        .collect();
    matches.sort();
    matches
}

fn glob_one(dir: &Path, pattern: &str) -> Result<PathBuf, ImportFailure> {
    glob_paths(dir, pattern).into_iter().next().ok_or_else(|| {
        ImportFailure::new(ImportStage::Extract, ImportFailureCategory::ArchiveInvalid)
    })
}

fn count_elements(
    path: &Path,
    element: &str,
    mut progress: impl FnMut() -> Result<(), ImportFailure>,
) -> Result<i32, ImportFailure> {
    let file = File::open(path).map_err(|error| ImportFailure::from(error.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    let mut buffer = Vec::new();
    let mut count = 0_i32;
    let mut last_position = 0;
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event) | Event::Empty(event))
                if event.name().as_ref() == element.as_bytes() =>
            {
                count += 1;
            }
            Ok(Event::Eof) => return Ok(count),
            Ok(_) => {}
            Err(_error) => {
                return Err(ImportFailure::new(
                    ImportStage::ParseAmpp,
                    ImportFailureCategory::XmlInvalid,
                ));
            }
        }
        let position = reader.buffer_position();
        if position.saturating_sub(last_position) >= 1024 * 1024 {
            progress()?;
            last_position = position;
        }
        buffer.clear();
    }
}

fn text_fragment(event: Event<'_>) -> Result<String, ImportFailure> {
    match event {
        Event::Text(event) => {
            let raw = event
                .xml10_content()
                .map_err(|error| ImportFailure::from(error.to_string()))?;
            quick_xml::escape::unescape(&raw)
                .map(|text| text.into_owned())
                .map_err(|error| ImportFailure::from(error.to_string()))
        }
        Event::CData(event) => event
            .xml10_content()
            .map(|text| text.into_owned())
            .map_err(|error| ImportFailure::from(error.to_string())),
        Event::GeneralRef(event) => {
            let name = event
                .decode()
                .map_err(|error| ImportFailure::from(error.to_string()))?;
            quick_xml::escape::unescape(&format!("&{name};"))
                .map(|text| text.into_owned())
                .map_err(|error| ImportFailure::from(error.to_string()))
        }
        _ => unreachable!(),
    }
}

fn parse_ampp_names(
    path: &Path,
    counts: &mut Counts,
    progress: &mpsc::UnboundedSender<Counts>,
) -> Result<HashMap<String, AmppName>, ImportFailure> {
    let file = File::open(path).map_err(|error| ImportFailure::from(error.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut names = HashMap::new();
    let mut in_ampp = false;
    let mut ampp_depth = 0;
    let mut current_tag: Option<String> = None;
    let mut nested_depth = 0;
    let mut appid = String::new();
    let mut name = String::new();
    let mut apid = String::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == "AMPP" {
                    if in_ampp {
                        return Err(ImportFailure::with_summary(
                            ImportStage::ParseAmpp,
                            ImportFailureCategory::RecordInvalid,
                            "Nested AMPP record in release XML",
                        ));
                    }
                    in_ampp = true;
                    ampp_depth = 1;
                    current_tag = None;
                    nested_depth = 0;
                    appid.clear();
                    name.clear();
                    apid.clear();
                } else if in_ampp {
                    if current_tag.is_some() {
                        nested_depth += 1;
                    } else if ampp_depth == 1 && matches!(tag.as_str(), "APPID" | "NM" | "APID") {
                        current_tag = Some(tag);
                    }
                    ampp_depth += 1;
                }
            }
            Ok(event @ (Event::Text(_) | Event::CData(_) | Event::GeneralRef(_))) => {
                if let Some(tag) = &current_tag {
                    let text = text_fragment(event)?;
                    match tag.as_str() {
                        "APPID" => appid.push_str(&text),
                        "NM" => name.push_str(&text),
                        "APID" => apid.push_str(&text),
                        _ => {}
                    }
                }
            }
            Ok(Event::Empty(event)) if event.name().as_ref() == b"AMPP" => {
                counts.processed += 1;
                emit_progress(progress, counts, false);
            }
            Ok(Event::End(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == "AMPP" {
                    in_ampp = false;
                    ampp_depth = 0;
                    counts.processed += 1;
                    if !appid.trim().is_empty() && !name.trim().is_empty() {
                        names.insert(
                            appid.clone(),
                            AmppName {
                                name: name.clone(),
                                amp_code: (!apid.is_empty()).then(|| apid.clone()),
                            },
                        );
                    }
                    emit_progress(progress, counts, false);
                } else if in_ampp {
                    ampp_depth -= 1;
                    if current_tag.is_some() {
                        if nested_depth == 0 {
                            current_tag = None;
                        } else {
                            nested_depth -= 1;
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_error) => {
                return Err(ImportFailure::new(
                    ImportStage::ParseAmpp,
                    ImportFailureCategory::XmlInvalid,
                ));
            }
        }
        buffer.clear();
    }
    Ok(names)
}

fn parse_gtins(
    path: &Path,
    names: &HashMap<String, AmppName>,
    today: NaiveDate,
    counts: &mut Counts,
    progress: &mpsc::UnboundedSender<Counts>,
) -> Result<Vec<GtinParsed>, ImportFailure> {
    let file = File::open(path).map_err(|error| ImportFailure::from(error.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut records = Vec::new();
    let mut in_ampp = false;
    let mut in_gtindata = false;
    let mut ampp_depth = 0;
    let mut gtindata_depth = 0;
    let mut current_tag: Option<String> = None;
    let mut nested_depth = 0;
    let mut amppid = String::new();
    let mut gtin = String::new();
    let mut enddt = String::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == "AMPP" {
                    if in_ampp {
                        return Err(ImportFailure::with_summary(
                            ImportStage::ParseGtin,
                            ImportFailureCategory::RecordInvalid,
                            "Nested AMPP record in GTIN XML",
                        ));
                    }
                    in_ampp = true;
                    ampp_depth = 1;
                    in_gtindata = false;
                    current_tag = None;
                    nested_depth = 0;
                    amppid.clear();
                } else if tag == "GTINDATA" && in_ampp {
                    if in_gtindata {
                        return Err(ImportFailure::with_summary(
                            ImportStage::ParseGtin,
                            ImportFailureCategory::RecordInvalid,
                            "Nested GTINDATA record in GTIN XML",
                        ));
                    }
                    in_gtindata = true;
                    ampp_depth += 1;
                    gtindata_depth = 1;
                    current_tag = None;
                    nested_depth = 0;
                    gtin.clear();
                    enddt.clear();
                } else if in_ampp {
                    if current_tag.is_some() {
                        nested_depth += 1;
                    } else if (!in_gtindata && ampp_depth == 1 && tag == "AMPPID")
                        || (in_gtindata
                            && gtindata_depth == 1
                            && matches!(tag.as_str(), "GTIN" | "ENDDT"))
                    {
                        current_tag = Some(tag);
                    }
                    ampp_depth += 1;
                    if in_gtindata {
                        gtindata_depth += 1;
                    }
                }
            }
            Ok(event @ (Event::Text(_) | Event::CData(_) | Event::GeneralRef(_))) => {
                if let Some(tag) = &current_tag {
                    let text = text_fragment(event)?;
                    match tag.as_str() {
                        "AMPPID" if !in_gtindata => amppid.push_str(&text),
                        "GTIN" if in_gtindata => gtin.push_str(&text),
                        "ENDDT" if in_gtindata => enddt.push_str(&text),
                        _ => {}
                    }
                }
            }
            Ok(Event::Empty(event)) if event.name().as_ref() == b"GTINDATA" && in_ampp => {
                counts.processed += 1;
                records.push(GtinParsed::SkipInvalid);
                emit_progress(progress, counts, false);
            }
            Ok(Event::End(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == "AMPP" {
                    in_ampp = false;
                    ampp_depth = 0;
                } else if tag == "GTINDATA" && in_gtindata {
                    in_gtindata = false;
                    ampp_depth -= 1;
                    gtindata_depth = 0;
                    counts.processed += 1;
                    records.push(classify_gtin(&amppid, &gtin, &enddt, names, today)?);
                    emit_progress(progress, counts, false);
                } else if in_ampp {
                    ampp_depth -= 1;
                    if in_gtindata {
                        gtindata_depth -= 1;
                    }
                    if current_tag.is_some() {
                        if nested_depth == 0 {
                            current_tag = None;
                        } else {
                            nested_depth -= 1;
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_error) => {
                return Err(ImportFailure::new(
                    ImportStage::ParseGtin,
                    ImportFailureCategory::XmlInvalid,
                ));
            }
        }
        buffer.clear();
    }
    Ok(records)
}

fn classify_gtin(
    amppid: &str,
    gtin: &str,
    enddt: &str,
    names: &HashMap<String, AmppName>,
    today: NaiveDate,
) -> Result<GtinParsed, ImportFailure> {
    if gtin.trim().is_empty() {
        return Ok(GtinParsed::SkipInvalid);
    }
    let enddt = enddt.trim();
    if !enddt.is_empty() {
        let date = NaiveDate::parse_from_str(enddt, "%Y-%m-%d").map_err(|_| {
            ImportFailure::new(ImportStage::ParseGtin, ImportFailureCategory::RecordInvalid)
        })?;
        if date <= today {
            return Ok(GtinParsed::SkipExpired);
        }
    }
    if amppid.is_empty() {
        return Ok(GtinParsed::SkipMissingName);
    }
    let Some(ampp) = names.get(amppid) else {
        return Ok(GtinParsed::SkipMissingName);
    };
    let gtin = normalize_gtin(gtin);
    if gtin.is_empty() {
        return Ok(GtinParsed::SkipInvalid);
    }
    let display = ampp.name.clone();
    let stripped = strip_trailing_parens(&display);
    Ok(GtinParsed::Record {
        gtin,
        code: amppid.to_owned(),
        amp_code: ampp.amp_code.clone(),
        vmp_name: (stripped != display).then_some(stripped),
        display,
    })
}

fn strip_trailing_parens(display: &str) -> String {
    TRAILING_PARENS.replace(display, "").trim().to_owned()
}

fn emit_progress(progress: &mpsc::UnboundedSender<Counts>, counts: &Counts, force: bool) {
    if force || (counts.processed > 0 && counts.processed % PROGRESS_BATCH == 0) {
        let _ = progress.send(counts.clone());
    }
}

struct SupplementaryFiles {
    groups: PathBuf,
    families: PathBuf,
    memberships: PathBuf,
}

fn supplementary_files(dir: &Path) -> Option<SupplementaryFiles> {
    let groups = optional_glob(dir, "f_trade_family_group2_0*.xml")?;
    let families = optional_glob(dir, "f_trade_family2_0*.xml")?;
    let memberships = optional_glob(dir, "f_amp_trade_family2_0*.xml")?;
    Some(SupplementaryFiles {
        groups,
        families,
        memberships,
    })
}

fn optional_glob(dir: &Path, pattern: &str) -> Option<PathBuf> {
    let matches = glob_paths(dir, pattern);
    if matches.len() == 1 {
        matches.into_iter().next()
    } else {
        None
    }
}

fn release_date_from_filename(path: &Path) -> Option<Date> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".xml")?;
    let suffix = stem.get(stem.len().checked_sub(6)?..)?;
    if !suffix.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let day: u32 = suffix[0..2].parse().ok()?;
    let month: u32 = suffix[2..4].parse().ok()?;
    let year: i32 = 2000 + suffix[4..6].parse::<i32>().ok()?;
    NaiveDate::from_ymd_opt(year, month, day)
}

struct TradeFamilyData {
    groups: Vec<(String, String)>,
    families: Vec<(String, String, Option<String>)>,
    memberships: Vec<(String, String)>,
    released_on: Option<Date>,
}

fn parse_supplementary(
    files: &SupplementaryFiles,
) -> Result<Option<TradeFamilyData>, ImportFailure> {
    let groups = parse_code_names(&files.groups, "TRADE_FAMILY_GROUP", "TFGID")?;
    let families = parse_families(&files.families)?;
    let memberships = parse_memberships(&files.memberships)?;
    if groups.is_empty() || families.is_empty() {
        return Ok(None);
    }
    let group_codes: HashSet<&str> = groups.iter().map(|(code, _)| code.as_str()).collect();
    let family_codes: HashSet<&str> = families.iter().map(|(code, _, _)| code.as_str()).collect();
    let membership_codes: HashSet<&str> = memberships.iter().map(|(amp, _)| amp.as_str()).collect();
    if group_codes.len() != groups.len()
        || family_codes.len() != families.len()
        || membership_codes.len() != memberships.len()
        || families.iter().any(|(_, _, group)| {
            group
                .as_deref()
                .is_some_and(|code| !group_codes.contains(code))
        })
        || memberships
            .iter()
            .any(|(_, family)| !family_codes.contains(family.as_str()))
    {
        return Ok(None);
    }
    let released_on = [&files.groups, &files.families, &files.memberships]
        .into_iter()
        .filter_map(|file| release_date_from_filename(file))
        .max();
    Ok(Some(TradeFamilyData {
        groups,
        families,
        memberships,
        released_on,
    }))
}

fn parse_optional_supplementary(files: &SupplementaryFiles) -> Option<TradeFamilyData> {
    match parse_supplementary(files) {
        Ok(data) => data,
        Err(_error) => {
            tracing::warn!(error.type = "supplementary_metadata", "NHS dm+d supplementary metadata could not be read");
            None
        }
    }
}

fn parse_code_names(
    path: &Path,
    element: &str,
    code_tag: &str,
) -> Result<Vec<(String, String)>, ImportFailure> {
    let file = File::open(path).map_err(|error| ImportFailure::from(error.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut rows = Vec::new();
    let mut in_element = false;
    let mut current_tag: Option<String> = None;
    let mut code = String::new();
    let mut name = String::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == element {
                    in_element = true;
                    code.clear();
                    name.clear();
                } else if in_element {
                    current_tag = Some(tag);
                }
            }
            Ok(event @ (Event::Text(_) | Event::CData(_) | Event::GeneralRef(_))) => {
                if let Some(tag) = &current_tag {
                    let text = text_fragment(event)?;
                    if tag.as_str() == code_tag {
                        code.push_str(&text);
                    } else if tag == "NM" {
                        name.push_str(&text);
                    }
                }
            }
            Ok(Event::End(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == element {
                    in_element = false;
                    if !code.trim().is_empty() && !name.trim().is_empty() {
                        rows.push((code.clone(), name.clone()));
                    }
                } else if current_tag.as_deref() == Some(tag.as_str()) {
                    current_tag = None;
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_error) => {
                return Err(ImportFailure::new(
                    ImportStage::ParseSupplementary,
                    ImportFailureCategory::XmlInvalid,
                ));
            }
        }
        buffer.clear();
    }
    Ok(rows)
}

fn parse_families(path: &Path) -> Result<Vec<(String, String, Option<String>)>, ImportFailure> {
    let file = File::open(path).map_err(|error| ImportFailure::from(error.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut rows = Vec::new();
    let mut in_element = false;
    let mut current_tag: Option<String> = None;
    let mut code = String::new();
    let mut name = String::new();
    let mut group = String::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == "TRADE_FAMILY" {
                    in_element = true;
                    code.clear();
                    name.clear();
                    group.clear();
                } else if in_element {
                    current_tag = Some(tag);
                }
            }
            Ok(event @ (Event::Text(_) | Event::CData(_) | Event::GeneralRef(_))) => {
                if let Some(tag) = &current_tag {
                    let text = text_fragment(event)?;
                    match tag.as_str() {
                        "TFID" => code.push_str(&text),
                        "NM" => name.push_str(&text),
                        "TFGID" => group.push_str(&text),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == "TRADE_FAMILY" {
                    in_element = false;
                    if !code.trim().is_empty() && !name.trim().is_empty() {
                        rows.push((
                            code.clone(),
                            name.clone(),
                            (!group.trim().is_empty()).then(|| group.clone()),
                        ));
                    }
                } else if current_tag.as_deref() == Some(tag.as_str()) {
                    current_tag = None;
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_error) => {
                return Err(ImportFailure::new(
                    ImportStage::ParseSupplementary,
                    ImportFailureCategory::XmlInvalid,
                ));
            }
        }
        buffer.clear();
    }
    Ok(rows)
}

fn parse_memberships(path: &Path) -> Result<Vec<(String, String)>, ImportFailure> {
    let file = File::open(path).map_err(|error| ImportFailure::from(error.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut rows = Vec::new();
    let mut in_element = false;
    let mut current_tag: Option<String> = None;
    let mut amp = String::new();
    let mut family = String::new();
    let mut startdt = String::new();
    let mut enddt = String::new();
    let today = Utc::now().date_naive();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == "AMP_TRADE_FAMILY" {
                    in_element = true;
                    amp.clear();
                    family.clear();
                    startdt.clear();
                    enddt.clear();
                } else if in_element {
                    current_tag = Some(tag);
                }
            }
            Ok(event @ (Event::Text(_) | Event::CData(_) | Event::GeneralRef(_))) => {
                if let Some(tag) = &current_tag {
                    let text = text_fragment(event)?;
                    match tag.as_str() {
                        "APID" => amp.push_str(&text),
                        "TFID" => family.push_str(&text),
                        "STARTDT" => startdt.push_str(&text),
                        "ENDDT" => enddt.push_str(&text),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(event)) => {
                let tag = String::from_utf8_lossy(event.name().as_ref()).into_owned();
                if tag == "AMP_TRADE_FAMILY" {
                    in_element = false;
                    if membership_active(&startdt, &enddt, today)
                        && !amp.trim().is_empty()
                        && !family.trim().is_empty()
                    {
                        rows.push((amp.clone(), family.clone()));
                    }
                } else if current_tag.as_deref() == Some(tag.as_str()) {
                    current_tag = None;
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_error) => {
                return Err(ImportFailure::new(
                    ImportStage::ParseSupplementary,
                    ImportFailureCategory::XmlInvalid,
                ));
            }
        }
        buffer.clear();
    }
    Ok(rows)
}

fn membership_active(startdt: &str, enddt: &str, today: NaiveDate) -> bool {
    let parse = |value: &str| NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d");
    (startdt.is_empty() || parse(startdt).is_ok_and(|date| date <= today))
        && (enddt.is_empty() || parse(enddt).is_ok_and(|date| date > today))
}

async fn drain_activity(
    db: &DatabaseConnection,
    run_id: i64,
    mut receiver: mpsc::UnboundedReceiver<()>,
) -> Result<(), ImportFailure> {
    while receiver.recv().await.is_some() {
        touch_run(db, run_id).await?;
    }
    Ok(())
}

async fn blocking_with_activity<T, F>(
    db: &DatabaseConnection,
    run_id: i64,
    operation: F,
) -> Result<T, ImportFailure>
where
    T: Send + 'static,
    F: FnOnce(mpsc::UnboundedSender<()>) -> Result<T, ImportFailure> + Send + 'static,
{
    let (sender, receiver) = mpsc::unbounded_channel();
    let work = tokio::task::spawn_blocking(move || operation(sender));
    let activity = drain_activity(db, run_id, receiver);
    finish_work(run_id, ImportStage::Activity.name(), work, activity).await
}

async fn finish_work<T>(
    run_id: i64,
    phase: &'static str,
    work: tokio::task::JoinHandle<Result<T, ImportFailure>>,
    activity: impl std::future::Future<Output = Result<(), ImportFailure>>,
) -> Result<T, ImportFailure> {
    let (result, liveness) = tokio::join!(work, activity);
    let result = result.unwrap_or_else(|error| {
        Err(if error.is_panic() {
            ImportFailure::new(ImportStage::Activity, ImportFailureCategory::Panicked)
        } else {
            ImportFailure::new(ImportStage::Activity, ImportFailureCategory::Cancelled)
        })
    });
    if result.is_err() && liveness.is_err() {
        tracing::warn!(
            medtracker.import.run_id = run_id,
            medtracker.import.stage = ImportStage::from_phase(phase).name(),
            medtracker.secondary_failure = "activity_reporting",
            "NHS import activity reporting also failed"
        );
    }
    let value = result?;
    liveness?;
    Ok(value)
}

pub(crate) async fn run_import(
    db: DatabaseConnection,
    run_id: i64,
    zip_path: PathBuf,
) -> Result<(), ImportFailure> {
    let total = ImportPhaseTimer::new(run_id, "total");
    let result = async {
        let extraction = ImportPhaseTimer::new(run_id, "extract");
        set_status(&db, run_id, 1, "Extracting release archive").await?;
        let zip_for_task = zip_path.clone();
        let extracted = blocking_with_activity(&db, run_id, move |activity| {
            let dir = tempfile::tempdir().map_err(|_| {
                ImportFailure::new(ImportStage::Extract, ImportFailureCategory::Storage)
            })?;
            extract::extract_with_progress(&zip_for_task, dir.path(), None, || {
                activity.send(()).map_err(|_| {
                    ImportFailure::new(
                        ImportStage::Activity,
                        ImportFailureCategory::ActivityUnreported,
                    )
                })
            })
            .map(|_| dir)
        })
        .await?;
        extraction.complete();
        import_extracted(&db, run_id, extracted.path()).await
    }
    .await;
    if result.is_ok() {
        total.complete();
    }
    result
}

async fn set_status(
    db: &DatabaseConnection,
    run_id: i64,
    status: i32,
    message: &str,
) -> Result<(), ImportFailure> {
    let changed = db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE nhs_dmd_imports SET status = $1, started_at = COALESCE(started_at, now()), log = COALESCE(log, '') || $2 || E'\\n', updated_at = now() WHERE id = $3 AND status < 4",
        [status.into(), message.into(), run_id.into()],
    ))
    .await
    .map_err(ImportFailure::database(ImportStage::Finalise))?;
    if changed.rows_affected() == 1 {
        Ok(())
    } else {
        Err(ImportFailure::new(
            ImportStage::Finalise,
            ImportFailureCategory::Inactive,
        ))
    }
}

async fn apply_progress(
    db: &DatabaseConnection,
    run_id: i64,
    counts: &Counts,
    status: i32,
) -> Result<(), ImportFailure> {
    let changed = db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE nhs_dmd_imports SET status = $1, total_records = $2, processed_records = $3, imported_count = $4, skipped_count = $5, created_count = $6, updated_count = $7, unchanged_count = $8, skipped_expired_count = $9, skipped_missing_name_count = $10, skipped_invalid_count = $11, updated_at = now() WHERE id = $12 AND status < 4",
        [
            status.into(),
            counts.total().into(),
            counts.processed.into(),
            counts.imported().into(),
            counts.skipped().into(),
            counts.created.into(),
            counts.updated.into(),
            counts.unchanged.into(),
            counts.skipped_expired.into(),
            counts.skipped_missing_name.into(),
            counts.skipped_invalid.into(),
            run_id.into(),
        ],
    ))
    .await
    .map_err(ImportFailure::database(ImportStage::Persist))?;
    if changed.rows_affected() == 1 {
        Ok(())
    } else {
        Err(ImportFailure::new(
            ImportStage::Finalise,
            ImportFailureCategory::Inactive,
        ))
    }
}

async fn touch_run(db: &impl ConnectionTrait, run_id: i64) -> Result<(), ImportFailure> {
    let changed = db
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE nhs_dmd_imports SET updated_at = now() WHERE id = $1 AND status < 4",
            [run_id.into()],
        ))
        .await
        .map_err(ImportFailure::database(ImportStage::Finalise))?;
    if changed.rows_affected() == 1 {
        Ok(())
    } else {
        Err(ImportFailure::new(
            ImportStage::Finalise,
            ImportFailureCategory::Inactive,
        ))
    }
}

async fn drain_progress(
    db: &DatabaseConnection,
    run_id: i64,
    mut receiver: mpsc::UnboundedReceiver<Counts>,
) -> Result<(), ImportFailure> {
    while let Some(snapshot) = receiver.recv().await {
        apply_progress(db, run_id, &snapshot, 3).await?;
    }
    Ok(())
}

async fn import_extracted(
    db: &DatabaseConnection,
    run_id: i64,
    dir: &Path,
) -> Result<(), ImportFailure> {
    let counting = ImportPhaseTimer::new(run_id, "count");
    set_status(db, run_id, 2, "Counting release records").await?;
    let ampp_file = glob_one(dir, "f_ampp2_3*.xml")?;
    let gtin_dir = dir.to_path_buf();
    let gtin_file = blocking_with_activity(db, run_id, move |activity| {
        find_gtin_file(&gtin_dir, || {
            activity.send(()).map_err(|_| {
                ImportFailure::new(
                    ImportStage::Activity,
                    ImportFailureCategory::ActivityUnreported,
                )
            })
        })
    })
    .await?;
    let ampp_count = ampp_file.clone();
    let gtin_count = gtin_file.clone();
    let (ampp_total, gtin_total) = blocking_with_activity(db, run_id, move |activity| {
        let mut signal = || {
            activity.send(()).map_err(|_| {
                ImportFailure::new(
                    ImportStage::Activity,
                    ImportFailureCategory::ActivityUnreported,
                )
            })
        };
        let ampp = count_elements(&ampp_count, "AMPP", &mut signal)?;
        let gtin = count_elements(&gtin_count, "GTINDATA", &mut signal)?;
        Ok::<_, ImportFailure>((ampp, gtin))
    })
    .await?;
    let counts = Counts {
        ampp_total,
        gtin_total,
        ..Default::default()
    };
    apply_progress(db, run_id, &counts, 2).await?;
    counting.complete();
    let parsing_ampp = ImportPhaseTimer::new(run_id, "parse_ampp");
    let (progress_tx, progress_rx) = mpsc::unbounded_channel::<Counts>();
    let ampp_parse = ampp_file.clone();
    let names_task = tokio::task::spawn_blocking(move || {
        let mut counts = Counts {
            ampp_total,
            gtin_total,
            ..Default::default()
        };
        let names = parse_ampp_names(&ampp_parse, &mut counts, &progress_tx)?;
        emit_progress(&progress_tx, &counts, true);
        Ok::<_, ImportFailure>((names, counts))
    });
    let drain = drain_progress(db, run_id, progress_rx);
    let (names, counts) = finish_work(run_id, "parse_ampp", names_task, drain).await?;
    let names = Arc::new(names);
    apply_progress(db, run_id, &counts, 3).await?;
    parsing_ampp.complete();
    let parsing_supplementary = ImportPhaseTimer::new(run_id, "parse_supplementary");
    let supplementary = if let Some(files) = supplementary_files(dir) {
        tokio::task::spawn_blocking(move || parse_optional_supplementary(&files))
            .await
            .map_err(|_error| {
                ImportFailure::with_summary(
                    ImportStage::ParseSupplementary,
                    ImportFailureCategory::Panicked,
                    "The import worker failed unexpectedly. Upload the release again.",
                )
            })?
    } else {
        None
    };
    parsing_supplementary.complete();
    let parsing_gtin = ImportPhaseTimer::new(run_id, "parse_gtin");
    let (gtin_tx, gtin_rx) = mpsc::unbounded_channel::<Counts>();
    let gtin_parse = gtin_file.clone();
    let names_for_parse = Arc::clone(&names);
    let gtin_task = tokio::task::spawn_blocking(move || {
        let today = Utc::now().date_naive();
        let mut counts = counts;
        let records = parse_gtins(&gtin_parse, &names_for_parse, today, &mut counts, &gtin_tx)?;
        emit_progress(&gtin_tx, &counts, true);
        Ok::<_, ImportFailure>((records, counts))
    });
    let drain = drain_progress(db, run_id, gtin_rx);
    let (records, mut counts) = finish_work(run_id, "parse_gtin", gtin_task, drain).await?;
    parsing_gtin.complete();
    let persisting = ImportPhaseTimer::new(run_id, "persist");
    let transaction = db
        .begin()
        .await
        .map_err(ImportFailure::database(ImportStage::Persist))?;
    touch_run(&transaction, run_id).await?;
    persist_relationships(&transaction, &names).await?;
    if let Some(data) = supplementary {
        persist_supplementary(&transaction, &data).await?;
    }
    persist_gtins(&transaction, &records, &mut counts).await?;
    finalize(&transaction, run_id, &counts).await?;
    persisting.complete();
    let committing = ImportPhaseTimer::new(run_id, "commit");
    transaction
        .commit()
        .await
        .map_err(ImportFailure::database(ImportStage::Commit))?;
    committing.complete();
    Ok(())
}

fn find_gtin_file(
    dir: &Path,
    progress: impl FnMut() -> Result<(), ImportFailure>,
) -> Result<PathBuf, ImportFailure> {
    if let Some(first) = glob_paths(dir, "f_gtin2_0*.xml").into_iter().next() {
        return Ok(first);
    }
    let Some(zip) = glob_paths(dir, "*GTIN.zip").into_iter().next() else {
        return Err(ImportFailure::new(
            ImportStage::Extract,
            ImportFailureCategory::ArchiveInvalid,
        ));
    };
    let dest = dir.join(format!("nested-gtin-{}", uuid::Uuid::new_v4()));
    extract::extract_with_progress(&zip, &dest, Some("f_gtin2_0*.xml"), progress)?;
    glob_paths(&dest, "f_gtin2_0*.xml")
        .into_iter()
        .next()
        .ok_or_else(|| {
            ImportFailure::new(ImportStage::Extract, ImportFailureCategory::ArchiveInvalid)
        })
}

async fn persist_relationships(
    transaction: &DatabaseTransaction,
    names: &HashMap<String, AmppName>,
) -> Result<(), ImportFailure> {
    nhs_dmd_ampp_relationship::Entity::delete_many()
        .exec(transaction)
        .await
        .map_err(ImportFailure::database(ImportStage::Persist))?;
    let now = Utc::now().naive_utc();
    let rows: Vec<nhs_dmd_ampp_relationship::ActiveModel> = names
        .iter()
        .filter_map(|(ampp_code, entry)| {
            entry
                .amp_code
                .as_ref()
                .filter(|amp_code| !amp_code.trim().is_empty())
                .map(|amp_code| nhs_dmd_ampp_relationship::ActiveModel {
                    ampp_code: Set(ampp_code.clone()),
                    amp_code: Set(amp_code.clone()),
                    created_at: Set(now),
                    updated_at: Set(now),
                    ..Default::default()
                })
        })
        .collect();
    for chunk in rows.chunks(INSERT_BATCH) {
        nhs_dmd_ampp_relationship::Entity::insert_many(chunk.to_vec())
            .exec(transaction)
            .await
            .map_err(ImportFailure::database(ImportStage::Persist))?;
    }
    Ok(())
}

async fn persist_gtins(
    transaction: &DatabaseTransaction,
    records: &[GtinParsed],
    counts: &mut Counts,
) -> Result<(), ImportFailure> {
    let existing: Vec<nhs_dmd_barcode::Model> = nhs_dmd_barcode::Entity::find()
        .all(transaction)
        .await
        .map_err(ImportFailure::database(ImportStage::Persist))?;
    let by_gtin: HashMap<String, nhs_dmd_barcode::Model> = existing
        .into_iter()
        .map(|row| (row.gtin.clone(), row))
        .collect();
    let now = Utc::now().naive_utc();
    let mut seen = HashSet::new();
    let mut upserts = Vec::new();
    for record in records {
        match record {
            GtinParsed::SkipExpired => counts.skipped_expired += 1,
            GtinParsed::SkipMissingName => counts.skipped_missing_name += 1,
            GtinParsed::SkipInvalid => counts.skipped_invalid += 1,
            GtinParsed::Record {
                gtin,
                code,
                amp_code,
                display,
                vmp_name,
            } => {
                if !seen.insert(gtin.clone()) {
                    counts.skipped_invalid += 1;
                } else {
                    let identical = by_gtin.get(gtin).is_some_and(|row| {
                        row.code == *code
                            && row.display == *display
                            && row.amp_code == *amp_code
                            && row.vmp_name == *vmp_name
                            && row.system == "https://dmd.nhs.uk"
                            && row.concept_class.as_deref() == Some("AMPP")
                    });
                    if by_gtin.contains_key(gtin) && identical {
                        counts.unchanged += 1;
                    } else {
                        if by_gtin.contains_key(gtin) {
                            counts.updated += 1;
                        } else {
                            counts.created += 1;
                        }
                        upserts.push(nhs_dmd_barcode::ActiveModel {
                            amp_code: Set(amp_code.clone()),
                            code: Set(code.clone()),
                            concept_class: Set(Some("AMPP".to_owned())),
                            created_at: Set(now),
                            display: Set(display.clone()),
                            gtin: Set(gtin.clone()),
                            system: Set("https://dmd.nhs.uk".to_owned()),
                            updated_at: Set(now),
                            vmp_name: Set(vmp_name.clone()),
                            ..Default::default()
                        });
                    }
                }
            }
        }
    }
    for chunk in upserts.chunks(INSERT_BATCH) {
        nhs_dmd_barcode::Entity::insert_many(chunk.to_vec())
            .on_conflict(
                sea_orm::sea_query::OnConflict::column(nhs_dmd_barcode::Column::Gtin)
                    .update_columns([
                        nhs_dmd_barcode::Column::AmpCode,
                        nhs_dmd_barcode::Column::Code,
                        nhs_dmd_barcode::Column::ConceptClass,
                        nhs_dmd_barcode::Column::Display,
                        nhs_dmd_barcode::Column::System,
                        nhs_dmd_barcode::Column::UpdatedAt,
                        nhs_dmd_barcode::Column::VmpName,
                    ])
                    .to_owned(),
            )
            .exec_without_returning(transaction)
            .await
            .map_err(ImportFailure::database(ImportStage::Persist))?;
    }
    Ok(())
}

async fn persist_supplementary(
    transaction: &DatabaseTransaction,
    data: &TradeFamilyData,
) -> Result<(), ImportFailure> {
    let now = Utc::now().naive_utc();
    let mut group_ids = HashMap::new();
    for (code, name) in &data.groups {
        let existing = nhs_dmd_trade_family_group::Entity::find()
            .filter(nhs_dmd_trade_family_group::Column::Code.eq(code))
            .one(transaction)
            .await
            .map_err(ImportFailure::database(ImportStage::Persist))?;
        let row = match existing {
            Some(existing) if existing.name == *name => existing,
            Some(existing) => {
                let mut active: nhs_dmd_trade_family_group::ActiveModel = existing.into();
                active.name = Set(name.clone());
                active.updated_at = Set(now);
                active
                    .update(transaction)
                    .await
                    .map_err(ImportFailure::database(ImportStage::Persist))?
            }
            None => nhs_dmd_trade_family_group::ActiveModel {
                code: Set(code.clone()),
                name: Set(name.clone()),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(transaction)
            .await
            .map_err(ImportFailure::database(ImportStage::Persist))?,
        };
        group_ids.insert(code.clone(), row.id);
    }
    let mut family_ids = HashMap::new();
    for (code, name, group_code) in &data.families {
        let group_id = group_code
            .as_ref()
            .and_then(|code| group_ids.get(code))
            .copied();
        let existing = nhs_dmd_trade_family::Entity::find()
            .filter(nhs_dmd_trade_family::Column::Code.eq(code))
            .one(transaction)
            .await
            .map_err(ImportFailure::database(ImportStage::Persist))?;
        let row = match existing {
            Some(existing)
                if existing.name == *name && existing.trade_family_group_id == group_id =>
            {
                existing
            }
            Some(existing) => {
                let mut active: nhs_dmd_trade_family::ActiveModel = existing.into();
                active.name = Set(name.clone());
                active.trade_family_group_id = Set(group_id);
                active.updated_at = Set(now);
                active
                    .update(transaction)
                    .await
                    .map_err(ImportFailure::database(ImportStage::Persist))?
            }
            None => nhs_dmd_trade_family::ActiveModel {
                code: Set(code.clone()),
                name: Set(name.clone()),
                trade_family_group_id: Set(group_id),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(transaction)
            .await
            .map_err(ImportFailure::database(ImportStage::Persist))?,
        };
        family_ids.insert(code.clone(), row.id);
    }
    nhs_dmd_amp_trade_family::Entity::delete_many()
        .exec(transaction)
        .await
        .map_err(ImportFailure::database(ImportStage::Persist))?;
    for (amp_code, family_code) in &data.memberships {
        let Some(family_id) = family_ids.get(family_code) else {
            continue;
        };
        nhs_dmd_amp_trade_family::ActiveModel {
            amp_code: Set(amp_code.clone()),
            trade_family_id: Set(*family_id),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        }
        .insert(transaction)
        .await
        .map_err(ImportFailure::database(ImportStage::Persist))?;
    }
    if let Some(released_on) = data.released_on {
        let exists = nhs_dmd_supplementary_release::Entity::find()
            .filter(nhs_dmd_supplementary_release::Column::ReleasedOn.eq(released_on))
            .one(transaction)
            .await
            .map_err(ImportFailure::database(ImportStage::Persist))?;
        if exists.is_none() {
            nhs_dmd_supplementary_release::ActiveModel {
                released_on: Set(released_on),
                created_at: Set(now),
                updated_at: Set(now),
                ..Default::default()
            }
            .insert(transaction)
            .await
            .map_err(ImportFailure::database(ImportStage::Persist))?;
        }
    }
    Ok(())
}

async fn finalize(
    db: &DatabaseTransaction,
    run_id: i64,
    counts: &Counts,
) -> Result<(), ImportFailure> {
    let changed = db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE nhs_dmd_imports SET status = 4, processed_records = $1, imported_count = $2, skipped_count = $3, created_count = $4, updated_count = $5, unchanged_count = $6, skipped_expired_count = $7, skipped_missing_name_count = $8, skipped_invalid_count = $9, completed_at = now(), error_message = NULL, updated_at = now() WHERE id = $10 AND status < 4",
        [
            counts.total().into(),
            counts.imported().into(),
            counts.skipped().into(),
            counts.created.into(),
            counts.updated.into(),
            counts.unchanged.into(),
            counts.skipped_expired.into(),
            counts.skipped_missing_name.into(),
            counts.skipped_invalid.into(),
            run_id.into(),
        ],
    ))
    .await
    .map_err(ImportFailure::database(ImportStage::Commit))?;
    if changed.rows_affected() == 1 {
        Ok(())
    } else {
        Err(ImportFailure::new(
            ImportStage::Finalise,
            ImportFailureCategory::Inactive,
        ))
    }
}

pub(crate) async fn fail_run(
    db: &DatabaseConnection,
    run_id: i64,
    message: &str,
) -> Result<(), sea_orm::DbErr> {
    db
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE nhs_dmd_imports SET status = 5, completed_at = now(), error_message = $1, log = COALESCE(log, '') || $1 || E'\\n', updated_at = now() WHERE id = $2 AND status < 4",
            [message.into(), run_id.into()],
        ))
        .await?;
    Ok(())
}

pub(crate) async fn fail_owned_run(
    db: &DatabaseConnection,
    owned_run: &nhs_dmd_import::Model,
    failure: &ImportFailure,
) -> Result<(), sea_orm::DbErr> {
    const STALE_MESSAGE: &str = "The import stopped making progress. Upload the release again.";
    if owned_run.status >= 4 {
        return Ok(());
    }
    let message = failure.summary();
    fail_run(db, owned_run.id, message).await?;
    if matches!(
        failure.category,
        ImportFailureCategory::Inactive | ImportFailureCategory::ActivityUnreported
    ) {
        return Ok(());
    }
    let transaction = db.begin().await?;
    let stale = nhs_dmd_import::Entity::find_by_id(owned_run.id)
        .filter(nhs_dmd_import::Column::Status.eq(5))
        .filter(nhs_dmd_import::Column::ErrorMessage.eq(STALE_MESSAGE))
        .filter(match &owned_run.archive_key {
            Some(key) => nhs_dmd_import::Column::ArchiveKey.eq(key.as_str()),
            None => nhs_dmd_import::Column::ArchiveKey.is_null(),
        })
        .filter(match &owned_run.archive_checksum {
            Some(checksum) => nhs_dmd_import::Column::ArchiveChecksum.eq(checksum.as_str()),
            None => nhs_dmd_import::Column::ArchiveChecksum.is_null(),
        })
        .lock_exclusive()
        .one(&transaction)
        .await?;
    if let Some(stale) = stale {
        let log = format!(
            "{}{STALE_MESSAGE}\n{message}\n",
            stale.log.as_deref().unwrap_or_default()
        );
        let mut active: nhs_dmd_import::ActiveModel = stale.into();
        active.error_message = Set(Some(message.to_owned()));
        active.log = Set(Some(log));
        active.updated_at = Set(Utc::now().naive_utc());
        active.update(&transaction).await?;
    }
    transaction.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_failures_keep_their_origin() {
        use std::io::Write;
        let directory = tempfile::tempdir().unwrap();
        let archive = directory.path().join("release.zip");
        std::fs::write(&archive, b"not a zip release").unwrap();
        let invalid = extract::extract_with_progress(&archive, directory.path(), None, || Ok(()))
            .unwrap_err();
        assert_eq!(invalid.stage.name(), "extract");
        assert_eq!(invalid.category.name(), "archive_invalid");

        let missing = extract::extract_with_progress(
            &directory.path().join("missing"),
            directory.path(),
            None,
            || Ok(()),
        )
        .unwrap_err();
        assert_eq!(missing.category.name(), "storage");

        let mut writer = zip::ZipWriter::new(File::create(&archive).unwrap());
        writer
            .start_file("release.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"content").unwrap();
        writer.finish().unwrap();
        let activity =
            extract::extract_with_progress(&archive, &directory.path().join("out"), None, || {
                Err(ImportFailure::new(
                    ImportStage::Activity,
                    ImportFailureCategory::ActivityUnreported,
                ))
            })
            .unwrap_err();
        assert_eq!(activity.category.name(), "activity_unreported");
        assert_eq!(activity.stage.name(), "activity");
    }

    #[test]
    fn dmd_input_skips_barcodes_without_digits() {
        let names = HashMap::from([(
            "777".into(),
            AmppName {
                name: "Tablets".into(),
                amp_code: None,
            },
        )]);
        let today = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        assert!(matches!(
            classify_gtin("777", "---", "", &names, today).unwrap(),
            GtinParsed::SkipInvalid
        ));
    }

    #[test]
    fn dmd_input_barcode_without_digits_preserves_invalid_expiry_error() {
        let failure = classify_gtin(
            "777",
            "---",
            "not-a-date",
            &HashMap::new(),
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        )
        .err()
        .expect("invalid expiry must fail the import");
        assert_eq!(failure.stage.name(), "parse_gtin");
        assert_eq!(failure.category.name(), "record_invalid");
    }

    #[test]
    fn dmd_input_reads_only_complete_date_suffixes() {
        assert_eq!(release_date_from_filename(Path::new("é12345.xml")), None);
        assert_eq!(
            release_date_from_filename(Path::new("é311226.xml")),
            NaiveDate::from_ymd_opt(2026, 12, 31)
        );
    }

    #[test]
    fn dmd_input_membership_includes_start_and_excludes_end() {
        let today = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        assert!(membership_active("", "", today));
        assert!(membership_active(" 2026-01-01 ", "2026-01-02", today));
        assert!(!membership_active("", "2026-01-01", today));
        assert!(!membership_active("2026-01-02", "", today));
        assert!(!membership_active("invalid", "", today));
        assert!(!membership_active("", " ", today));
    }

    #[test]
    fn invalid_gtin_end_date_is_a_record_error() {
        let failure = classify_gtin(
            "1",
            "123",
            "invalid",
            &HashMap::new(),
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        )
        .err()
        .expect("invalid date");
        assert_eq!(failure.stage.name(), "parse_gtin");
        assert_eq!(failure.category.name(), "record_invalid");
    }

    #[tokio::test]
    async fn blocking_work_failure_survives_activity_failure() {
        let error = blocking_with_activity(&DatabaseConnection::default(), 1, |activity| {
            let _ = activity.send(());
            Err::<(), _>(ImportFailure::from("Specific release parsing failure"))
        })
        .await
        .unwrap_err();
        assert_eq!(
            error.summary(),
            ImportFailure::from("Specific release parsing failure").summary()
        );
    }

    #[tokio::test]
    async fn successful_work_does_not_hide_activity_failure() {
        let error = blocking_with_activity(&DatabaseConnection::default(), 1, |activity| {
            let _ = activity.send(());
            Ok(())
        })
        .await
        .unwrap_err();
        assert!(!error.summary().is_empty());
    }

    #[tokio::test]
    async fn ampp_and_gtin_failures_survive_progress_failure() {
        for (phase, xml, expected) in [
            (
                "parse_ampp",
                format!(
                    "<AMPPS>{}<AMPP><AMPP></AMPP></AMPP></AMPPS>",
                    "<AMPP/>".repeat(250)
                ),
                "Nested AMPP record in release XML",
            ),
            (
                "parse_gtin",
                format!(
                    "<AMPPS><AMPP>{}<GTINDATA><GTINDATA></GTINDATA></GTINDATA></AMPP></AMPPS>",
                    "<GTINDATA/>".repeat(250)
                ),
                "Nested GTINDATA record in GTIN XML",
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("release.xml");
            std::fs::write(&path, xml).unwrap();
            let (sender, receiver) = mpsc::unbounded_channel();
            let work = tokio::task::spawn_blocking(move || {
                let mut counts = Counts::default();
                if phase == "parse_ampp" {
                    parse_ampp_names(&path, &mut counts, &sender).map(|_| ())
                } else {
                    parse_gtins(
                        &path,
                        &HashMap::new(),
                        NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
                        &mut counts,
                        &sender,
                    )
                    .map(|_| ())
                }
            });
            let drain = async {
                let result = drain_progress(&DatabaseConnection::default(), 1, receiver).await;
                assert!(result.is_err());
                result
            };
            assert_eq!(
                finish_work(1, phase, work, drain)
                    .await
                    .unwrap_err()
                    .summary(),
                expected
            );
        }
    }

    #[tokio::test]
    async fn blocking_panic_is_not_replaced_by_activity_failure_or_exposed() {
        let error = blocking_with_activity(
            &DatabaseConnection::default(),
            1,
            |activity| -> Result<(), ImportFailure> {
                let _ = activity.send(());
                panic!("synthetic private panic payload");
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error.summary(), ImportFailureCategory::Panicked.summary());
    }

    #[test]
    fn self_nested_release_records_fail_without_publishing_partial_names_or_gtins() {
        let dir = tempfile::tempdir().unwrap();
        let ampp = dir.path().join("ampp.xml");
        std::fs::write(
            &ampp,
            "<AMPPS><AMPP><APPID>777</APPID><NM>Outer</NM><AMPP><APPID>999</APPID><NM>Inner</NM></AMPP></AMPP></AMPPS>",
        )
        .unwrap();
        let (sender, _receiver) = mpsc::unbounded_channel();
        assert!(parse_ampp_names(&ampp, &mut Counts::default(), &sender).is_err());

        let gtin = dir.path().join("gtin.xml");
        std::fs::write(
            &gtin,
            "<AMPPS><AMPP><AMPPID>777</AMPPID><GTINDATA><GTIN>5016298210989</GTIN><GTINDATA><GTIN>5016298210990</GTIN></GTINDATA></GTINDATA></AMPP></AMPPS>",
        )
        .unwrap();
        let names = HashMap::from([(
            "777".into(),
            AmppName {
                name: "Outer".into(),
                amp_code: None,
            },
        )]);
        assert!(
            parse_gtins(
                &gtin,
                &names,
                NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
                &mut Counts::default(),
                &sender,
            )
            .is_err()
        );
    }

    #[test]
    fn self_closing_elements_are_counted_and_invalid_gtins_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let ampp = dir.path().join("ampp.xml");
        std::fs::write(
            &ampp,
            "<AMPPS><AMPP><APPID>777</APPID><NM>Tablets</NM></AMPP><AMPP/></AMPPS>",
        )
        .unwrap();
        assert_eq!(count_elements(&ampp, "AMPP", || Ok(())).unwrap(), 2);
        let (sender, _receiver) = mpsc::unbounded_channel();
        let mut counts = Counts::default();
        let names = parse_ampp_names(&ampp, &mut counts, &sender).unwrap();
        assert_eq!(counts.processed, 2);
        assert_eq!(names.len(), 1);

        let gtin = dir.path().join("gtin.xml");
        std::fs::write(
            &gtin,
            "<AMPPS><AMPP><AMPPID>777</AMPPID><GTINDATA/></AMPP></AMPPS>",
        )
        .unwrap();
        assert_eq!(count_elements(&gtin, "GTINDATA", || Ok(())).unwrap(), 1);
        let mut counts = Counts::default();
        let records = parse_gtins(
            &gtin,
            &names,
            NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
            &mut counts,
            &sender,
        )
        .unwrap();
        assert_eq!(counts.processed, 1);
        assert!(matches!(records.as_slice(), [GtinParsed::SkipInvalid]));
    }

    #[test]
    fn malformed_supplementary_data_is_ignored_without_discarding_the_release() {
        let dir = tempfile::tempdir().unwrap();
        let groups = dir.path().join("f_trade_family_group2_0131026.xml");
        let families = dir.path().join("f_trade_family2_0131026.xml");
        let memberships = dir.path().join("f_amp_trade_family2_0131026.xml");
        std::fs::write(
            &groups,
            "<TRADE_FAMILY_GROUPS><TRADE_FAMILY_GROUP></TRADE_FAMILY_GROUPS>",
        )
        .unwrap();
        std::fs::write(&families, "<TRADE_FAMILIES><TRADE_FAMILY><TFID>1</TFID><NM>Family</NM></TRADE_FAMILY></TRADE_FAMILIES>").unwrap();
        std::fs::write(&memberships, "<AMP_TRADE_FAMILIES/>").unwrap();
        let files = SupplementaryFiles {
            groups,
            families,
            memberships,
        };
        assert!(parse_optional_supplementary(&files).is_none());
    }

    #[test]
    fn supplementary_trade_families_are_staged_and_duplicate_codes_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let groups = dir.path().join("f_trade_family_group2_0311026.xml");
        let families = dir.path().join("f_trade_family2_0311026.xml");
        let memberships = dir.path().join("f_amp_trade_family2_0311026.xml");
        std::fs::write(&groups, "<GROUPS><TRADE_FAMILY_GROUP><TFGID>G1</TFGID><NM>Trade &amp; <![CDATA[Co]]></NM></TRADE_FAMILY_GROUP></GROUPS>").unwrap();
        std::fs::write(&families, "<FAMILIES><TRADE_FAMILY><TFID>F1</TFID><NM>Family</NM><TFGID>G1</TFGID></TRADE_FAMILY></FAMILIES>").unwrap();
        std::fs::write(&memberships, "<MEMBERSHIPS><AMP_TRADE_FAMILY><APID>A1</APID><TFID>F1</TFID></AMP_TRADE_FAMILY></MEMBERSHIPS>").unwrap();
        let files = SupplementaryFiles {
            groups,
            families,
            memberships,
        };
        let data = parse_optional_supplementary(&files).unwrap();
        assert_eq!(data.groups, vec![("G1".into(), "Trade & Co".into())]);
        assert_eq!(
            data.families,
            vec![("F1".into(), "Family".into(), Some("G1".into()))]
        );
        assert_eq!(data.memberships, vec![("A1".into(), "F1".into())]);
        std::fs::write(&files.groups, "<GROUPS><TRADE_FAMILY_GROUP><TFGID>G1</TFGID><NM>Group</NM></TRADE_FAMILY_GROUP><TRADE_FAMILY_GROUP><TFGID>G1</TFGID><NM>Duplicate</NM></TRADE_FAMILY_GROUP></GROUPS>").unwrap();
        assert!(parse_optional_supplementary(&files).is_none());
    }

    #[test]
    fn whitespace_only_ampp_identity_and_name_are_not_catalogue_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ampp.xml");
        std::fs::write(&path, "<AMPPS><AMPP><APPID>   </APPID><NM>Missing code</NM></AMPP><AMPP><APPID>777</APPID><NM>   </NM></AMPP></AMPPS>").unwrap();
        let (sender, _receiver) = mpsc::unbounded_channel();
        let mut counts = Counts::default();
        assert!(
            parse_ampp_names(&path, &mut counts, &sender)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn malformed_gtin_end_date_fails_instead_of_publishing_unknown_expiry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gtin.xml");
        std::fs::write(&path, "<AMPPS><AMPP><AMPPID>777</AMPPID><GTINDATA><GTIN>5016298210989</GTIN><ENDDT>not-a-date</ENDDT></GTINDATA></AMPP></AMPPS>").unwrap();
        let names = HashMap::from([(
            "777".into(),
            AmppName {
                name: "Tablets".into(),
                amp_code: None,
            },
        )]);
        let (sender, _receiver) = mpsc::unbounded_channel();
        assert!(
            parse_gtins(
                &path,
                &names,
                NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
                &mut Counts::default(),
                &sender
            )
            .is_err()
        );
    }

    #[test]
    fn padded_gtin_end_date_is_compared_to_today() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gtin.xml");
        std::fs::write(&path, "<AMPPS><AMPP><AMPPID>777</AMPPID><GTINDATA><GTIN>5016298210989</GTIN><ENDDT> 2020-01-01 </ENDDT></GTINDATA></AMPP></AMPPS>").unwrap();
        let names = HashMap::from([(
            "777".into(),
            AmppName {
                name: "Tablets".into(),
                amp_code: None,
            },
        )]);
        let (sender, _receiver) = mpsc::unbounded_channel();
        let records = parse_gtins(
            &path,
            &names,
            NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
            &mut Counts::default(),
            &sender,
        )
        .unwrap();
        assert!(matches!(records[0], GtinParsed::SkipExpired));
    }

    #[test]
    fn xml_entity_references_remain_in_ampp_names_and_gtins() {
        let dir = tempfile::tempdir().unwrap();
        let ampp = dir.path().join("ampp.xml");
        std::fs::write(&ampp, "<AMPPS><AMPP><APPID>777</APPID><NM>Thornton &amp; Ross <![CDATA[& Co]]></NM></AMPP></AMPPS>").unwrap();
        let (sender, _receiver) = mpsc::unbounded_channel();
        let mut counts = Counts::default();
        let names = parse_ampp_names(&ampp, &mut counts, &sender).unwrap();
        assert_eq!(names["777"].name, "Thornton & Ross & Co");

        let gtin = dir.path().join("gtin.xml");
        std::fs::write(&gtin, "<AMPPS><AMPP><AMPPID>777</AMPPID><GTINDATA><GTIN>5016&#50;98210989</GTIN></GTINDATA></AMPP></AMPPS>").unwrap();
        let records = parse_gtins(
            &gtin,
            &names,
            NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
            &mut counts,
            &sender,
        )
        .unwrap();
        assert!(
            matches!(&records[0], GtinParsed::Record { gtin, display, .. } if gtin == "5016298210989" && display == "Thornton & Ross & Co")
        );
    }

    #[test]
    fn nested_terminal_parentheses_do_not_create_a_shortened_vmp_name() {
        for display in [
            "Day & Night capsules 1 x (2 x (6 caps + 2 caps))",
            "Capsules (manufacturer (pack))",
        ] {
            let names = HashMap::from([(
                "777".into(),
                AmppName {
                    name: display.into(),
                    amp_code: None,
                },
            )]);
            assert!(
                matches!(
                    classify_gtin(
                        "777",
                        "5016298210989",
                        "",
                        &names,
                        NaiveDate::from_ymd_opt(2026, 10, 13).unwrap()
                    )
                    .unwrap(),
                    GtinParsed::Record { vmp_name: None, .. }
                ),
                "{display}"
            );
        }
        let names = HashMap::from([(
            "777".into(),
            AmppName {
                name: "Capsules (manufacturer)  ".into(),
                amp_code: None,
            },
        )]);
        assert!(matches!(
            classify_gtin("777", "5016298210989", "", &names, NaiveDate::from_ymd_opt(2026, 10, 13).unwrap()).unwrap(),
            GtinParsed::Record { vmp_name: Some(name), .. } if name == "Capsules (manufacturer)"
        ));

        let names = HashMap::from([(
            "777".into(),
            AmppName {
                name: "Tablets (box)".into(),
                amp_code: None,
            },
        )]);
        assert!(
            matches!(classify_gtin("777", "5016298210989", "", &names, NaiveDate::from_ymd_opt(2026, 10, 13).unwrap()).unwrap(), GtinParsed::Record { vmp_name: Some(name), .. } if name == "Tablets")
        );
    }

    #[test]
    fn reports_counting_activity_before_the_xml_scan_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("many.xml");
        let mut xml = String::from("<AMPPS>");
        for _ in 0..20_000 {
            xml.push_str("<AMPP><APPID>777</APPID><NM>Scanner imported tablets</NM></AMPP>");
        }
        xml.push_str("</AMPPS>");
        std::fs::write(&path, xml).unwrap();
        let mut activity = 0;
        let total = count_elements(&path, "AMPP", || {
            activity += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(total, 20_000);
        assert!(activity > 0);
    }

    #[test]
    fn unrelated_nested_fields_do_not_replace_direct_ampp_or_gtin_values() {
        let dir = tempfile::tempdir().unwrap();
        let ampp = dir.path().join("ampp.xml");
        std::fs::write(
            &ampp,
            "<AMPPS><AMPP><APPID>777</APPID><NM>Correct tablets</NM><APID>888</APID><DETAILS><APPID>999</APPID><NM>Wrong tablets</NM><APID>000</APID></DETAILS></AMPP></AMPPS>",
        )
        .unwrap();
        let (sender, _receiver) = mpsc::unbounded_channel();
        let mut counts = Counts::default();
        let names = parse_ampp_names(&ampp, &mut counts, &sender).unwrap();
        assert_eq!(names["777"].name, "Correct tablets");
        assert_eq!(names["777"].amp_code.as_deref(), Some("888"));

        let gtin = dir.path().join("gtin.xml");
        std::fs::write(
            &gtin,
            "<AMPPS><AMPP><AMPPID>777</AMPPID><DETAILS><AMPPID>999</AMPPID></DETAILS><GTINDATA><GTIN>5016298210989</GTIN><DETAILS><GTIN>0000000000000</GTIN></DETAILS></GTINDATA></AMPP></AMPPS>",
        )
        .unwrap();
        let records = parse_gtins(
            &gtin,
            &names,
            NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
            &mut counts,
            &sender,
        )
        .unwrap();
        assert!(
            matches!(&records[0], GtinParsed::Record { gtin, code, .. } if gtin == "5016298210989" && code == "777")
        );
    }

    #[test]
    fn nested_text_retains_the_outer_ampp_and_gtin_fields() {
        let dir = tempfile::tempdir().unwrap();
        let ampp = dir.path().join("ampp.xml");
        std::fs::write(
            &ampp,
            "<AMPPS><AMPP><APPID>777</APPID><NM>Scanner <span>imported</span> tablets</NM><APID>888</APID></AMPP></AMPPS>",
        )
        .unwrap();
        let (sender, _receiver) = mpsc::unbounded_channel();
        let mut counts = Counts::default();
        let names = parse_ampp_names(&ampp, &mut counts, &sender).unwrap();
        assert_eq!(names["777"].name, "Scanner imported tablets");
        assert_eq!(names["777"].amp_code.as_deref(), Some("888"));

        let gtin = dir.path().join("gtin.xml");
        std::fs::write(
            &gtin,
            "<AMPPS><AMPP><AMPPID>777</AMPPID><GTINDATA><GTIN>5016<span>2982</span>10989</GTIN></GTINDATA></AMPP></AMPPS>",
        )
        .unwrap();
        let records = parse_gtins(
            &gtin,
            &names,
            NaiveDate::from_ymd_opt(2026, 10, 13).unwrap(),
            &mut counts,
            &sender,
        )
        .unwrap();
        assert!(
            matches!(&records[0], GtinParsed::Record { gtin, display, .. } if gtin == "5016298210989" && display == "Scanner imported tablets")
        );
    }

    #[test]
    fn failure_categories_store_fixed_summaries_without_error_text() {
        let sentinel = "ClinicalPanicSentinel-9f8e";
        let categories = [
            ImportFailureCategory::ArchiveInvalid,
            ImportFailureCategory::XmlInvalid,
            ImportFailureCategory::RecordInvalid,
            ImportFailureCategory::Storage,
            ImportFailureCategory::Database,
            ImportFailureCategory::Timeout,
            ImportFailureCategory::Cancelled,
            ImportFailureCategory::Panicked,
            ImportFailureCategory::Inactive,
            ImportFailureCategory::ActivityUnreported,
            ImportFailureCategory::Stale,
        ];
        for category in categories {
            let summary = category.summary();
            assert!(!summary.is_empty());
            assert!(summary.len() < 160);
            assert!(!summary.contains(sentinel));
        }
        let raw = format!("XML parse failed near sentinel {sentinel} in <ampp>");
        let failure = ImportFailure::from(raw);
        assert!(!failure.summary().contains(sentinel));
        assert!(!failure.to_string().contains(sentinel));
        let mapped =
            ImportFailure::database(ImportStage::Count)(sea_orm::DbErr::Custom("x".into()));
        assert_eq!(mapped.category.name(), "database");
        assert_eq!(mapped.stage.name(), "count");
    }
}

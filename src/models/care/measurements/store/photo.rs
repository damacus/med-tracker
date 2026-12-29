use std::io::Cursor;

use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ImageFormat, ImageReader, Limits, codecs::jpeg::JpegEncoder};
use sea_orm::{
    DatabaseTransaction, QuerySelect, QueryTrait, Set,
    entity::prelude::*,
    sea_query::{Asterisk, ExprTrait, Func, Query},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use super::{Kind, OperationError, TenantTransaction, household_scope, measurement};

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, PartialEq, Eq, sea_orm::DeriveEntityModel)]
#[sea_orm(table_name = "measurement_photos")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub measurement_id: Uuid,
    pub jpeg: Vec<u8>,
}

#[derive(Copy, Clone, Debug, sea_orm::EnumIter, sea_orm::DeriveRelation)]
pub enum Relation {}
impl sea_orm::ActiveModelBehavior for ActiveModel {}

const MAX_BYTES: usize = 1024 * 1024;
const MAX_DIMENSION: u32 = 2048;
const MAX_PDF_PHOTOS: u64 = 30;
const MAX_PDF_BYTES: i64 = 15 * 1024 * 1024;
static DECODERS: Semaphore = Semaphore::const_new(2);

pub(crate) struct Photo {
    jpeg: Vec<u8>,
    pub(super) digest: [u8; 32],
}

fn invalid() -> OperationError {
    OperationError::Validation {
        details: json!({"reading_photo":["Use a JPEG crop no larger than 2048 × 2048 pixels or 1 MiB."]}),
    }
}

pub(crate) async fn decode(encoded: &str) -> Result<Photo, OperationError> {
    if encoded.is_empty() || encoded.len() > MAX_BYTES.div_ceil(3) * 4 {
        return Err(invalid());
    }

    let slot = DECODERS
        .try_acquire()
        .map_err(|_| OperationError::Unavailable)?;
    let upload = STANDARD.decode(encoded).map_err(|_| invalid())?;
    if upload.len() > MAX_BYTES || image::guess_format(&upload).ok() != Some(ImageFormat::Jpeg) {
        return Err(invalid());
    }

    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let mut reader = ImageReader::with_format(Cursor::new(&upload), ImageFormat::Jpeg);
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_DIMENSION);
        limits.max_image_height = Some(MAX_DIMENSION);
        limits.max_alloc = Some(32 * 1024 * 1024);
        reader.limits(limits);
        let pixels = reader.decode().map_err(|_| invalid())?;
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 80)
            .encode_image(&pixels)
            .map_err(|_| invalid())?;
        if jpeg.len() > MAX_BYTES {
            return Err(invalid());
        }
        Ok(Photo {
            jpeg,
            digest: Sha256::digest(upload).into(),
        })
    })
    .await
    .map_err(|_| OperationError::unavailable("reading_photo_decode"))?
}

pub(super) async fn insert(
    db: &DatabaseTransaction,
    id: Uuid,
    photo: &Photo,
) -> Result<(), OperationError> {
    Entity::insert(ActiveModel {
        measurement_id: Set(id),
        jpeg: Set(photo.jpeg.clone()),
    })
    .exec_without_returning(db)
    .await?;
    Ok(())
}

pub(super) async fn purge(db: &DatabaseTransaction, id: Uuid) -> Result<(), OperationError> {
    Entity::delete_by_id(id).exec(db).await?;
    Ok(())
}

fn query(readings: Select<measurement::Entity>) -> Select<Entity> {
    Entity::find().filter(
        Column::MeasurementId.in_subquery(
            readings
                .filter(measurement::Column::Kind.eq(Kind::BloodPressure.as_str()))
                .filter(measurement::Column::DeletedAt.is_null())
                .select_only()
                .column(measurement::Column::Id)
                .into_query(),
        ),
    )
}

fn with_ids(readings: Select<measurement::Entity>, ids: &[Uuid]) -> Select<Entity> {
    query(readings.filter(measurement::Column::Id.is_in(ids.iter().copied())))
}

async fn available_ids(
    db: &DatabaseTransaction,
    readings: Select<measurement::Entity>,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, OperationError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(with_ids(readings, ids)
        .select_only()
        .column(Column::MeasurementId)
        .into_tuple::<Uuid>()
        .all(db)
        .await?)
}

pub(crate) async fn available(
    tenant: &TenantTransaction,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, OperationError> {
    available_ids(tenant.transaction(), household_scope(tenant), ids).await
}

pub(crate) async fn load(
    tenant: &TenantTransaction,
    ids: &[Uuid],
) -> Result<Vec<(Uuid, Vec<u8>)>, OperationError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let db = tenant.transaction();
    let photos = with_ids(household_scope(tenant), ids)
        .select_only()
        .column(Column::MeasurementId)
        .expr_as(
            Func::cust("octet_length").arg(Expr::col(Column::Jpeg.as_column_ref())),
            "size",
        )
        .limit(MAX_PDF_PHOTOS + 1)
        .into_tuple::<(Uuid, i32)>()
        .all(db)
        .await?;
    if photos.len() as u64 > MAX_PDF_PHOTOS
        || photos.iter().map(|(_, size)| i64::from(*size)).sum::<i64>() > MAX_PDF_BYTES
    {
        return Err(OperationError::Validation {
            details: json!({"reading_photos":["Choose a date range with at most 30 photos and 15 MiB of photo data."]}),
        });
    }
    if photos.is_empty() {
        return Ok(Vec::new());
    }

    let approved: Vec<Uuid> = photos.into_iter().map(|(id, _)| id).collect();
    Ok(with_ids(household_scope(tenant), &approved)
        .select_only()
        .columns([Column::MeasurementId, Column::Jpeg])
        .into_tuple::<(Uuid, Vec<u8>)>()
        .all(db)
        .await?)
}

pub(crate) fn current(
    tenant: &TenantTransaction,
    person_id: i64,
    revisions: &[(Uuid, i64)],
) -> Result<Expr, OperationError> {
    if revisions.is_empty() {
        return Ok(Expr::val(true));
    }
    let count = i64::try_from(revisions.len()).map_err(|_| OperationError::Unavailable)?;
    let expected = Query::select()
        .column(Asterisk)
        .from_values(revisions.iter().copied(), "included_readings")
        .to_owned();
    let readings = household_scope(tenant)
        .filter(measurement::Column::PersonId.eq(person_id))
        .filter(
            Expr::tuple([
                Expr::col(measurement::Column::Id.as_column_ref()),
                Expr::col(measurement::Column::Version.as_column_ref()),
            ])
            .in_subquery(expected),
        );
    Ok(Expr::exists(
        query(readings)
            .select_only()
            .expr(Expr::val(1))
            .having(Expr::col(Asterisk).count().eq(count))
            .into_query(),
    ))
}

fn personal_readings(person_id: i64) -> Select<measurement::Entity> {
    measurement::Entity::find().filter(measurement::Column::PersonId.eq(person_id))
}

pub(crate) async fn personal_available(
    db: &DatabaseTransaction,
    person_id: i64,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, OperationError> {
    available_ids(db, personal_readings(person_id), ids).await
}

fn personal_photo(person_id: i64, id: Uuid, version: i64) -> Select<Entity> {
    query(
        personal_readings(person_id)
            .filter(measurement::Column::Id.eq(id))
            .filter(measurement::Column::Version.eq(version)),
    )
}

pub(crate) async fn personal_load(
    db: &DatabaseTransaction,
    person_id: i64,
    id: Uuid,
    version: i64,
) -> Result<Vec<u8>, OperationError> {
    personal_photo(person_id, id, version)
        .select_only()
        .column(Column::Jpeg)
        .into_tuple::<Vec<u8>>()
        .one(db)
        .await?
        .ok_or(OperationError::NotFound)
}

pub(crate) async fn personal_verify(
    db: &DatabaseTransaction,
    person_id: i64,
    id: Uuid,
    version: i64,
) -> Result<(), OperationError> {
    personal_photo(person_id, id, version)
        .select_only()
        .column(Column::MeasurementId)
        .into_tuple::<Uuid>()
        .one(db)
        .await?
        .map(|_| ())
        .ok_or(OperationError::NotFound)
}

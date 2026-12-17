use sea_orm::{FromJsonQueryResult, prelude::Decimal};
use serde::{Deserialize, Serialize};

use super::{Component, Kind, decimal, invalid};
use crate::models::errors::OperationError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Site {
    Ear,
    Oral,
    Forehead,
    Axillary,
    Rectal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Arm {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Posture {
    Seated,
    Standing,
    Lying,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Context {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<Site>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arm: Option<Arm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posture: Option<Posture>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) enum TemperatureUnit {
    #[serde(rename = "Cel")]
    Celsius,
    #[serde(rename = "[degF]")]
    Fahrenheit,
}

impl TemperatureUnit {
    fn code(self) -> &'static str {
        match self {
            Self::Celsius => "Cel",
            Self::Fahrenheit => "[degF]",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, FromJsonQueryResult)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Vitals {
    Temperature {
        value: Decimal,
        unit: TemperatureUnit,
        site: Option<Site>,
    },
    BloodPressure {
        systolic: Decimal,
        diastolic: Decimal,
        pulse: Option<Decimal>,
        arm: Option<Arm>,
        posture: Option<Posture>,
    },
}

impl Vitals {
    pub(super) fn temperature(
        components: &[Component],
        context: Context,
    ) -> Result<Self, OperationError> {
        let [component] = components else {
            return Err(invalid());
        };
        if component.code != "temperature" || context.arm.is_some() || context.posture.is_some() {
            return Err(invalid());
        }
        let unit = match component.unit.as_str() {
            "Cel" => TemperatureUnit::Celsius,
            "[degF]" => TemperatureUnit::Fahrenheit,
            _ => return Err(invalid()),
        };
        Ok(Self::Temperature {
            value: decimal(&component.value, true)?,
            unit,
            site: context.site,
        })
    }

    pub(super) fn blood_pressure(
        components: &[Component],
        context: Context,
    ) -> Result<Self, OperationError> {
        if !(2..=3).contains(&components.len()) || context.site.is_some() {
            return Err(invalid());
        }
        let mut systolic = None;
        let mut diastolic = None;
        let mut pulse = None;
        for component in components {
            let destination = match (component.code.as_str(), component.unit.as_str()) {
                ("systolic", "mm[Hg]") => &mut systolic,
                ("diastolic", "mm[Hg]") => &mut diastolic,
                ("pulse", "/min") => &mut pulse,
                _ => return Err(invalid()),
            };
            if destination.is_some() {
                return Err(invalid());
            }
            *destination = Some(decimal(&component.value, false)?);
        }
        Ok(Self::BloodPressure {
            systolic: systolic.ok_or_else(invalid)?,
            diastolic: diastolic.ok_or_else(invalid)?,
            pulse,
            arm: context.arm,
            posture: context.posture,
        })
    }

    pub(super) fn kind(&self) -> Kind {
        match self {
            Self::Temperature { .. } => Kind::Temperature,
            Self::BloodPressure { .. } => Kind::BloodPressure,
        }
    }

    pub(super) fn components(&self) -> (Vec<Component>, Vec<Component>, Context) {
        match *self {
            Self::Temperature { value, unit, site } => {
                let celsius = match unit {
                    TemperatureUnit::Celsius => value,
                    TemperatureUnit::Fahrenheit => ((value - Decimal::from(32)) * Decimal::from(5)
                        / Decimal::from(9))
                    .round_dp(8),
                };
                (
                    vec![Component::new("temperature", value, unit.code())],
                    vec![Component::new("temperature", celsius.normalize(), "Cel")],
                    Context {
                        site,
                        ..Context::default()
                    },
                )
            }
            Self::BloodPressure {
                systolic,
                diastolic,
                pulse,
                arm,
                posture,
            } => {
                let mut components = vec![
                    Component::new("systolic", systolic, "mm[Hg]"),
                    Component::new("diastolic", diastolic, "mm[Hg]"),
                ];
                if let Some(pulse) = pulse {
                    components.push(Component::new("pulse", pulse, "/min"));
                }
                (
                    components.clone(),
                    components,
                    Context {
                        arm,
                        posture,
                        ..Context::default()
                    },
                )
            }
        }
    }
}

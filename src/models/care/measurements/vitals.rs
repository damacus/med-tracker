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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Activity {
    Resting,
    Standing,
    Exercising,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MealContext {
    Fasting,
    BeforeMeal,
    AfterMeal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) enum GlucoseUnit {
    #[serde(rename = "mmol/L")]
    MillimolesPerLitre,
    #[serde(rename = "mg/dL")]
    MilligramsPerDecilitre,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) enum LengthUnit {
    #[serde(rename = "cm")]
    Centimetres,
    #[serde(rename = "[in_i]")]
    Inches,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Context {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<Site>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arm: Option<Arm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posture: Option<Posture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meal_context: Option<MealContext>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<Arm>,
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
    WeightImperial {
        stones: Decimal,
        pounds: Decimal,
    },
    Height {
        centimetres: Decimal,
    },
    HeightImperial {
        feet: Decimal,
        inches: Decimal,
    },
    Pulse {
        value: Decimal,
        activity: Option<Activity>,
    },
    OxygenSaturation {
        value: Decimal,
    },
    BloodGlucose {
        value: Decimal,
        unit: GlucoseUnit,
        meal_context: Option<MealContext>,
    },
    Pain {
        value: Decimal,
        body_location: Option<String>,
    },
    BodyMeasurement {
        value: Decimal,
        unit: LengthUnit,
        body_location: String,
        side: Option<Arm>,
    },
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
        if component.code != "temperature"
            || context
                != (Context {
                    site: context.site,
                    ..Context::default()
                })
        {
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
        if !(2..=3).contains(&components.len())
            || context
                != (Context {
                    arm: context.arm,
                    posture: context.posture,
                    ..Context::default()
                })
        {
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
            Self::WeightImperial { .. } => Kind::BodyWeight,
            Self::Height { .. } | Self::HeightImperial { .. } => Kind::Height,
            Self::Pulse { .. } => Kind::Pulse,
            Self::OxygenSaturation { .. } => Kind::OxygenSaturation,
            Self::BloodGlucose { .. } => Kind::BloodGlucose,
            Self::Pain { .. } => Kind::Pain,
            Self::BodyMeasurement { .. } => Kind::BodyMeasurement,
            Self::Temperature { .. } => Kind::Temperature,
            Self::BloodPressure { .. } => Kind::BloodPressure,
        }
    }

    pub(super) fn components(&self) -> (Vec<Component>, Vec<Component>, Context) {
        fn scalar(
            code: &str,
            value: Decimal,
            unit: &str,
            normalised: Component,
            context: Context,
        ) -> (Vec<Component>, Vec<Component>, Context) {
            (
                vec![Component::new(code, value, unit)],
                vec![normalised],
                context,
            )
        }

        fn same(
            code: &str,
            value: Decimal,
            unit: &str,
            context: Context,
        ) -> (Vec<Component>, Vec<Component>, Context) {
            scalar(
                code,
                value,
                unit,
                Component::new(code, value.normalize(), unit),
                context,
            )
        }

        match *self {
            Self::WeightImperial { stones, pounds } => {
                let kg = (stones * Decimal::from(14) + pounds) * Decimal::new(45359237, 8);
                (
                    vec![
                        Component::new("mass", stones, "[stone_av]"),
                        Component::new("pounds", pounds, "[lb_av]"),
                    ],
                    vec![Component::new("mass", kg.normalize(), "kg")],
                    Context::default(),
                )
            }
            Self::Height { centimetres } => same("height", centimetres, "cm", Context::default()),
            Self::HeightImperial { feet, inches } => {
                let centimetres = (feet * Decimal::from(12) + inches) * Decimal::new(254, 2);
                (
                    vec![
                        Component::new("height", feet, "[ft_i]"),
                        Component::new("inches", inches, "[in_i]"),
                    ],
                    vec![Component::new("height", centimetres.normalize(), "cm")],
                    Context::default(),
                )
            }
            Self::Pulse { value, activity } => same(
                "pulse",
                value,
                "/min",
                Context {
                    activity,
                    ..Context::default()
                },
            ),
            Self::OxygenSaturation { value } => {
                same("oxygen_saturation", value, "%", Context::default())
            }
            Self::BloodGlucose {
                value,
                unit,
                meal_context,
            } => {
                let (unit, mmol_per_litre) = match unit {
                    GlucoseUnit::MillimolesPerLitre => ("mmol/L", value),
                    GlucoseUnit::MilligramsPerDecilitre => {
                        ("mg/dL", (value / Decimal::new(180156, 4)).round_dp(8))
                    }
                };
                scalar(
                    "blood_glucose",
                    value,
                    unit,
                    Component::new("blood_glucose", mmol_per_litre.normalize(), "mmol/L"),
                    Context {
                        meal_context,
                        ..Context::default()
                    },
                )
            }
            Self::Pain {
                value,
                ref body_location,
            } => same(
                "pain",
                value,
                "1",
                Context {
                    body_location: body_location.clone(),
                    ..Context::default()
                },
            ),
            Self::BodyMeasurement {
                value,
                unit,
                ref body_location,
                side,
            } => {
                let (unit, centimetres) = match unit {
                    LengthUnit::Centimetres => ("cm", value),
                    LengthUnit::Inches => ("[in_i]", value * Decimal::new(254, 2)),
                };
                scalar(
                    "circumference",
                    value,
                    unit,
                    Component::new("circumference", centimetres.normalize(), "cm"),
                    Context {
                        body_location: Some(body_location.clone()),
                        side,
                        ..Context::default()
                    },
                )
            }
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

use sea_orm::prelude::Decimal;

use super::{
    Component, Kind, decimal, invalid,
    vitals::{Context, GlucoseUnit, LengthUnit, Vitals},
};
use crate::models::errors::OperationError;

fn nonnegative(raw: &str) -> Result<Decimal, OperationError> {
    if raw.starts_with('-') {
        return Err(invalid());
    }
    decimal(raw, true)
}

pub(super) fn compound(
    major: &Component,
    minor: &Component,
    radix: u32,
) -> Result<(Decimal, Decimal, Decimal), OperationError> {
    let major = nonnegative(&major.value)?;
    let minor = nonnegative(&minor.value)?;
    let radix = Decimal::from(radix);
    let total = major * radix + minor;
    if !major.fract().is_zero() || minor >= radix || total <= Decimal::ZERO {
        return Err(invalid());
    }
    Ok((major, minor, total))
}

pub(super) fn validate(
    kind: Kind,
    components: &[Component],
    context: Context,
) -> Result<Vitals, OperationError> {
    let ordinary = match kind {
        Kind::Pulse => Context {
            activity: context.activity,
            ..Context::default()
        },
        Kind::BloodGlucose => Context {
            meal_context: context.meal_context,
            ..Context::default()
        },
        Kind::Pain => Context {
            body_location: context.body_location.clone(),
            ..Context::default()
        },
        Kind::BodyMeasurement => Context {
            body_location: context.body_location.clone(),
            side: context.side,
            ..Context::default()
        },
        _ => Context::default(),
    };
    if context != ordinary
        || context.body_location.as_ref().is_some_and(|location| {
            location.is_empty()
                || location.trim() != location
                || location.chars().count() > 80
                || location.chars().any(char::is_control)
        })
    {
        return Err(invalid());
    }
    if kind == Kind::Height
        && let [feet, inches] = components
        && (feet.code.as_str(), feet.unit.as_str()) == ("height", "[ft_i]")
        && (inches.code.as_str(), inches.unit.as_str()) == ("inches", "[in_i]")
    {
        let (feet, inches, _) = compound(feet, inches, 12)?;
        return Ok(Vitals::HeightImperial { feet, inches });
    }
    let [component] = components else {
        return Err(invalid());
    };
    let value = if matches!(kind, Kind::OxygenSaturation | Kind::Pain) {
        nonnegative(&component.value)?
    } else {
        decimal(&component.value, false)?
    };
    let reading = match (kind, component.code.as_str(), component.unit.as_str()) {
        (Kind::Height, "height", "cm") => Vitals::Height { centimetres: value },
        (Kind::Pulse, "pulse", "/min") => Vitals::Pulse {
            value,
            activity: context.activity,
        },
        (Kind::OxygenSaturation, "oxygen_saturation", "%")
            if (Decimal::ZERO..=Decimal::from(100)).contains(&value) =>
        {
            Vitals::OxygenSaturation { value }
        }
        (Kind::BloodGlucose, "blood_glucose", unit @ ("mmol/L" | "mg/dL")) => {
            Vitals::BloodGlucose {
                value,
                unit: if unit == "mg/dL" {
                    GlucoseUnit::MilligramsPerDecilitre
                } else {
                    GlucoseUnit::MillimolesPerLitre
                },
                meal_context: context.meal_context,
            }
        }
        (Kind::Pain, "pain", "1") if (Decimal::ZERO..=Decimal::from(10)).contains(&value) => {
            Vitals::Pain {
                value,
                body_location: context.body_location,
            }
        }
        (Kind::BodyMeasurement, "circumference", unit @ ("cm" | "[in_i]")) => {
            Vitals::BodyMeasurement {
                value,
                unit: if unit == "[in_i]" {
                    LengthUnit::Inches
                } else {
                    LengthUnit::Centimetres
                },
                body_location: context.body_location.ok_or_else(invalid)?,
                side: context.side,
            }
        }
        _ => return Err(invalid()),
    };
    Ok(reading)
}

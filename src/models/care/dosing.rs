use sea_orm::prelude::Decimal;

pub(crate) const DOSE_UNITS: &[&str] = &[
    "tablet", "capsule", "gummy", "mg", "ml", "g", "mcg", "IU", "spray", "drop", "sachet", "pad",
];

pub fn parse_decimal_text(text: &str) -> Option<Decimal> {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let mut parts = unsigned.split('.');
    let whole = parts.next()?;
    if whole.is_empty() || !whole.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if let Some(fraction) = parts.next()
        && (fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    if parts.next().is_some() {
        return None;
    }
    Decimal::from_str_exact(text).ok()
}

pub(super) fn storage_decimal(value: Decimal, integer: u32, fraction: u32) -> Option<Decimal> {
    let limit = Decimal::from(10_i64.pow(integer));
    (value.abs() < limit && value.normalize().scale() <= fraction).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_storage_limits_and_scale() {
        for sign in [1, -1] {
            let inside = Decimal::new(sign * 9_999_999_999, 2);
            assert_eq!(storage_decimal(inside, 8, 2), Some(inside));
            assert!(storage_decimal(Decimal::new(sign * 100_000_000, 0), 8, 2).is_none());
        }
        assert!(storage_decimal(Decimal::new(1231, 3), 8, 2).is_none());
        assert_eq!(
            storage_decimal(Decimal::new(12300, 4), 8, 2)
                .unwrap()
                .scale(),
            4
        );
    }

    #[test]
    fn decimal_text_requires_plain_digits_and_preserves_scale() {
        assert_eq!(parse_decimal_text("0"), Some(Decimal::ZERO));
        assert_eq!(parse_decimal_text("-2.30").unwrap().to_string(), "-2.30");
        for invalid in ["", "-", ".5", "1.", "1.2.3", "+1", " 1", "1e3", "1_000"] {
            assert_eq!(parse_decimal_text(invalid), None, "{invalid:?}");
        }
    }
}

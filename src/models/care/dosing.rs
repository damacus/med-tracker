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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_text_requires_plain_digits_and_preserves_scale() {
        assert_eq!(parse_decimal_text("0"), Some(Decimal::ZERO));
        assert_eq!(parse_decimal_text("-2.30").unwrap().to_string(), "-2.30");
        for invalid in ["", "-", ".5", "1.", "1.2.3", "+1", " 1", "1e3", "1_000"] {
            assert_eq!(parse_decimal_text(invalid), None, "{invalid:?}");
        }
    }
}

const KEYS: [&str; 9] = [
    "forest",
    "flower",
    "sun",
    "paw",
    "rabbit",
    "bird",
    "rocket",
    "sailing-boat",
    "bicycle",
];

pub(crate) fn key(code: i32) -> Option<&'static str> {
    let number = usize::try_from(code).ok()?;
    KEYS.get(number.checked_sub(1)?).copied()
}

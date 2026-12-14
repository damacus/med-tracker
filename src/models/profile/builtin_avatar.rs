pub(crate) const KEYS: [&str; 9] = [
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

#[derive(Clone, Copy)]
pub(crate) struct BuiltInAvatar(i32);

impl BuiltInAvatar {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let offset = KEYS.iter().position(|&key| key == value)?;
        i32::try_from(offset + 1).ok().map(Self)
    }

    pub(crate) fn code(self) -> i32 {
        self.0
    }
}

pub(crate) fn key(code: i32) -> Option<&'static str> {
    let number = usize::try_from(code).ok()?;
    KEYS.get(number.checked_sub(1)?).copied()
}

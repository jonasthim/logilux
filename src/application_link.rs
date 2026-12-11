use std::{num::NonZeroU32, path::Path};

pub(crate) enum ApplicationLink<'a> {
    Executable(&'a Path),
    Steam(NonZeroU32),
}

impl<'a> ApplicationLink<'a> {
    pub(crate) fn parse(text: &'a str) -> Option<Self> {
        if let Some(id) = text.strip_prefix("steam:") {
            return steam_app_id(id).map(Self::Steam);
        }
        let path = Path::new(text);
        path.is_absolute().then_some(Self::Executable(path))
    }
}

pub(crate) fn steam_app_id(text: &str) -> Option<NonZeroU32> {
    if text.len() > 10 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

pub(crate) const OFFLINE: &str = "RASP_OFFLINE";

pub(crate) fn means_on(value: &OsStr) -> bool {
    let value = value.to_string_lossy();
    let value = value.trim();
    !["", "0", "false", "no", "off"]
        .iter()
        .any(|off| value.eq_ignore_ascii_case(off))
}

pub(crate) fn is_on(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| means_on(&value))
}

pub(crate) fn is_offline() -> bool {
    is_on(OFFLINE)
}

pub(crate) fn given(name: &str) -> Option<OsString> {
    std::env::var_os(name).filter(|value| !value.is_empty())
}

pub(crate) fn path(name: &str) -> Option<PathBuf> {
    given(name).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_that_means_no_is_off() {
        for value in ["", " ", "0", "false", "False", "no", "NO", "off", " 0 "] {
            assert!(!means_on(OsStr::new(value)), "{value}");
        }
        for value in ["1", "true", "yes", "on", "2", "x"] {
            assert!(means_on(OsStr::new(value)), "{value}");
        }
    }
}

use std::sync::LazyLock;

use regex::Regex;

static INCLUDED_FILE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^([ \t>]*;*-+)8(<-)").ok());

#[cfg(feature = "js")]
pub(super) fn has(text: &str) -> bool {
    INCLUDED_FILE
        .as_ref()
        .is_some_and(|line| line.is_match(text))
}

#[cfg(feature = "python")]
pub(crate) fn hidden(text: &str) -> Option<(char, String)> {
    let line = INCLUDED_FILE.as_ref()?;
    if !line.is_match(text) {
        return None;
    }
    let mark = ('\u{E000}'..='\u{F8FF}').find(|private| !text.contains(*private))?;
    let hidden = line.replace_all(text, format!("${{1}}{mark}${{2}}"));
    Some((mark, hidden.into_owned()))
}

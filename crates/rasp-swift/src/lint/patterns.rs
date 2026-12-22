use std::sync::{LazyLock, RwLock};

use regex::Regex;
use rustc_hash::FxHashMap;

static COMPILED: LazyLock<RwLock<FxHashMap<String, Option<Regex>>>> =
    LazyLock::new(RwLock::default);

pub fn compiled(pattern: &str) -> Option<Regex> {
    if let Ok(known) = COMPILED.read()
        && let Some(regex) = known.get(pattern)
    {
        return regex.clone();
    }
    let regex = Regex::new(pattern).ok();
    if let Ok(mut known) = COMPILED.write() {
        known.insert(pattern.to_owned(), regex.clone());
    }
    regex
}

#[cfg(test)]
mod tests {
    use super::compiled;

    #[test]
    fn invalid_patterns_are_none() {
        assert!(compiled("(").is_none());
        assert!(compiled("(").is_none());
        assert!(compiled("^a$").is_some_and(|regex| regex.is_match("a")));
    }
}

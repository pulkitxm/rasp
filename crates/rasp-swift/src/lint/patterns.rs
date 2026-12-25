use std::sync::{Arc, LazyLock, RwLock};

use fancy_regex::{Match, Regex};
use rustc_hash::FxHashMap;

static COMPILED: LazyLock<RwLock<FxHashMap<String, Option<Pattern>>>> =
    LazyLock::new(RwLock::default);

#[derive(Clone, Debug)]
pub struct Pattern(Arc<Regex>);

impl Pattern {
    pub fn is_match(&self, text: &str) -> bool {
        self.0.is_match(text).unwrap_or(false)
    }

    pub fn find_iter<'t>(&self, text: &'t str) -> impl Iterator<Item = Match<'t>> {
        self.0.find_iter(text).map_while(Result::ok)
    }
}

pub fn compiled(pattern: &str) -> Option<Pattern> {
    if let Ok(known) = COMPILED.read()
        && let Some(regex) = known.get(pattern)
    {
        return regex.clone();
    }
    let regex = Regex::new(pattern).ok().map(Arc::new).map(Pattern);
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

    #[test]
    fn patterns_can_look_around() {
        assert!(compiled("^(?!a)").is_some_and(|regex| regex.is_match("b")));
    }
}

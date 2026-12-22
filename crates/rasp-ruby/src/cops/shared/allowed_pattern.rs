use crate::cop::Cx;
use crate::ruby_regex::Regexp;

#[derive(Debug)]
pub struct AllowedPatterns(Result<Vec<Regexp>, String>);

impl AllowedPatterns {
    #[must_use]
    pub fn new(cx: &Cx<'_>) -> Self {
        Self::with(cx, |pattern| Regexp::compile(pattern, ""))
    }

    #[must_use]
    pub fn whole(cx: &Cx<'_>) -> Self {
        Self::with(cx, |pattern| {
            Regexp::compile(&format!(r"\A{pattern}\z"), "")
        })
    }

    fn with(cx: &Cx<'_>, compile: impl Fn(&str) -> Result<Regexp, String>) -> Self {
        let read = |keys: [&str; 2]| keys.map(|key| cx.config.strings(key)).concat();
        let mut patterns = read(["AllowedPatterns", "IgnoredPatterns"]);
        let is_regexp = |key: &&str| {
            cx.config.get(key).is_some_and(|value| {
                value.as_regexp().is_some()
                    || value
                        .as_array()
                        .is_some_and(|items| items.iter().any(|item| item.as_regexp().is_some()))
            })
        };
        let deprecated = ["IgnoredMethods", "ExcludedMethods"];
        if deprecated.iter().any(is_regexp) {
            patterns.extend(read(deprecated));
        }
        Self(patterns.iter().map(|pattern| compile(pattern)).collect())
    }

    #[must_use]
    pub fn matches(&self, cx: &Cx<'_>, line: &str) -> bool {
        match &self.0 {
            Ok(patterns) => patterns.iter().any(|pattern| pattern.is_match(line)),
            Err(_) => {
                cx.abort();
                true
            }
        }
    }
}

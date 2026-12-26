use crate::ruby_regex::Regexp;

pub(super) fn replaced(text: &str, pattern: &Regexp, replacement: &str) -> String {
    pattern.replace_all(text, |found| {
        let kept = found.get(1).map_or("", |kept| kept.as_str());
        format!("{replacement}{kept}")
    })
}

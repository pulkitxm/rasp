use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::ruby_regex::Regexp;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(ForbidRbiOutsideOfAllowedPaths),
    ..CopDef::new("Sorbet/ForbidRBIOutsideOfAllowedPaths")
};

struct ForbidRbiOutsideOfAllowedPaths;

fn is_allowed(pattern: &str, path: &str) -> bool {
    if path.starts_with('.') && !pattern.starts_with(['.', '\\']) {
        return false;
    }
    let mut text = r"\A".to_owned();
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        match character {
            '*' => text += "(?m:.*)",
            '?' => text += "(?m:.)",
            '[' => text += "[",
            ']' => text += "]",
            '!' if text.ends_with('[') => text += "^",
            '-' if text.contains('[') => text += "-",
            '\\' => text += &regex::escape(&characters.next().unwrap_or('\\').to_string()),
            other => text += &regex::escape(&other.to_string()),
        }
    }
    text += r"\z";
    Regexp::compile(&text, "").is_ok_and(|pattern| pattern.is_match(path))
}

impl<'a> Cop<'a> for ForbidRbiOutsideOfAllowedPaths {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let paths = cx.config.get("AllowedPaths").and_then(Value::as_array);
        let is_set = |path: &&Value| **path != Value::Nil;
        let text = |path: &Value| path.to_string();
        let paths: Option<Vec<_>> =
            paths.map(|paths| paths.iter().filter(is_set).map(text).collect());
        let path = cx.all.smart_path(cx.path());
        let message = match paths.as_deref() {
            None => "AllowedPaths expects an array".to_owned(),
            Some([]) => "AllowedPaths cannot be empty".to_owned(),
            Some(paths) if paths.iter().any(|allowed| is_allowed(allowed, &path)) => return,
            Some(paths) => format!("RBI file path should match one of: {}", paths.join(", ")),
        };
        cx.offense(cx.range(0, 0), message);
    }
}

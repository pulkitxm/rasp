use std::path::Path;

use regex::{RegexSet, RegexSetBuilder, escape};

use crate::characters::split_first_character;

const WILDCARDS: [char; 3] = ['*', '?', '['];
const MAXIMUM_ALTERNATIVES: usize = 1024;
const AND_BELOW: &str = "(?:/.*)?";
const BELOW: &str = "(?:/.*)?/";

#[derive(Clone, Debug)]
pub struct Scope {
    root: String,
    included: Option<RegexSet>,
    excluded: RegexSet,
}

impl Scope {
    pub fn new(root: &Path, included: &[String], excluded: &[String]) -> Result<Self, String> {
        let root = standardized(&with_slashes(root));
        let mut includes = Vec::new();
        for entry in included {
            includes.extend(included_patterns(&root, entry)?);
        }
        let excludes = excluded.iter().map(|entry| excluded_pattern(&root, entry));
        Ok(Self {
            included: (!included.is_empty())
                .then(|| set(includes, false))
                .transpose()?,
            excluded: set(excludes, true)?,
            root,
        })
    }

    pub fn accepts(&self, relative: &Path) -> bool {
        let below = format!("/{}", with_slashes(relative));
        let path = format!("{}{below}", self.root);
        self.included
            .as_ref()
            .is_none_or(|included| included.is_match(&path))
            && !self.excluded.is_match(&path)
            && !self.excluded.is_match(&below)
    }
}

fn set(patterns: impl IntoIterator<Item = String>, ignores_case: bool) -> Result<RegexSet, String> {
    RegexSetBuilder::new(
        patterns
            .into_iter()
            .map(|pattern| format!("^(?:{pattern}){AND_BELOW}$")),
    )
    .dot_matches_new_line(true)
    .case_insensitive(ignores_case)
    .build()
    .map_err(|error| error.to_string())
}

pub fn absolute(directory: &Path, entry: &str) -> String {
    let entry = with_slashes(Path::new(entry));
    let has_drive = cfg!(windows) && entry.get(1..2) == Some(":");
    if entry.starts_with('/') || has_drive {
        standardized(&entry)
    } else {
        standardized(&format!("{}/{entry}", with_slashes(directory)))
    }
}

pub fn with_slashes(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.trim_start_matches(r"\\?\").replace('\\', "/")
    } else {
        text.into_owned()
    }
}

fn standardized(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let has_drive = cfg!(windows) && parts.first().is_some_and(|part| part.ends_with(':'));
    if parts.is_empty() {
        String::new()
    } else if has_drive {
        parts.join("/")
    } else {
        format!("/{}", parts.join("/"))
    }
}

fn below<'a>(root: &str, entry: &'a str) -> Option<&'a str> {
    entry
        .strip_prefix(root)
        .filter(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn excluded_pattern(root: &str, entry: &str) -> String {
    below(root, entry).map_or_else(
        || filename_pattern(entry),
        |rest| format!("{}{}", escape(root), filename_pattern(rest)),
    )
}

fn filename_pattern(text: &str) -> String {
    let mut pattern = String::new();
    let mut rest = text;
    while let Some((first, after_first)) = split_first_character(rest) {
        if let Some(after) = rest.strip_prefix("**/")
            && !after.is_empty()
        {
            pattern.push_str("(?:.*/)?");
            rest = after;
        } else if first == '*' {
            pattern.push_str(".*");
            rest = rest.trim_start_matches('*');
        } else if first == '?' {
            pattern.push('.');
            rest = after_first;
        } else if let Some((class, after)) = Class::read(rest) {
            pattern.push_str(&class.pattern(""));
            rest = after;
        } else {
            pattern.push_str(&escape(first.encode_utf8(&mut [0; 4])));
            rest = after_first;
        }
    }
    pattern
}

fn included_patterns(root: &str, entry: &str) -> Result<Vec<String>, String> {
    let (prefix, rest) = below(root, entry).map_or(("", entry), |rest| (root, rest));
    let prefix = escape(prefix);
    let rest = rest.trim_start_matches('/');
    if rest.is_empty() {
        Ok(vec![prefix])
    } else if rest.contains(WILDCARDS) {
        expanded(&prefix, rest)
    } else {
        Ok(vec![format!("{prefix}/{}", escape(rest))])
    }
}

fn expanded(prefix: &str, rest: &str) -> Result<Vec<String>, String> {
    let Some((literal, rest)) = rest.split_once("**") else {
        return Ok(alternatives(rest)?
            .iter()
            .filter_map(|path| glob_pattern(path))
            .map(|path| format!("{prefix}/{path}"))
            .collect());
    };
    if literal.contains(WILDCARDS) {
        return Ok(Vec::new());
    }
    let literal = literal.trim_end_matches('/');
    let directory = if literal.is_empty() {
        prefix.to_owned()
    } else {
        format!("{prefix}/{}", escape(literal))
    };
    let rest = rest.trim_start_matches('/');
    if rest.is_empty() {
        return Ok(vec![directory]);
    }
    let directory = format!("{directory}{}", BELOW.trim_end_matches('/'));
    expanded(&directory, rest)
}

fn alternatives(path: &str) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    let mut open = vec![path.to_owned()];
    while let Some(path) = open.pop() {
        if open.len() + done.len() > MAXIMUM_ALTERNATIVES {
            return Err(format!("`{path}` has too many alternatives in braces"));
        }
        match first_braces(&path) {
            Some((before, choices, after)) => open.extend(
                choices
                    .iter()
                    .map(|choice| format!("{before}{choice}{after}")),
            ),
            None => done.push(path),
        }
    }
    Ok(done)
}

fn first_braces(path: &str) -> Option<(&str, Vec<&str>, &str)> {
    path.match_indices('{').find_map(|(open, brace)| {
        let before = path.get(..open)?;
        let inner = path.get(open + brace.len()..)?;
        let mut choices = Vec::new();
        let mut depth = 0_usize;
        let mut start = 0;
        for (index, byte) in inner.bytes().enumerate() {
            match byte {
                b'{' => depth += 1,
                b',' if depth == 0 => {
                    choices.push(inner.get(start..index)?);
                    start = index + 1;
                }
                b'}' if depth == 0 => {
                    choices.push(inner.get(start..index)?);
                    let after = inner.get(index + 1..)?;
                    return (index > 0).then_some((before, choices, after));
                }
                b'}' => depth -= 1,
                _ => {}
            }
        }
        None
    })
}

fn glob_pattern(path: &str) -> Option<String> {
    let parts: Option<Vec<String>> = path
        .split('/')
        .filter(|part| !part.is_empty())
        .map(|part| segment_pattern(&Token::all(part), true))
        .collect();
    parts.map(|parts| parts.join("/"))
}

fn segment_pattern(tokens: &[Token], is_start: bool) -> Option<String> {
    let Some((first, rest)) = tokens.split_first() else {
        return (!is_start).then(String::new);
    };
    if !is_start {
        let first = first.pattern("/");
        return Some(format!("{first}{}", segment_pattern(rest, false)?));
    }
    match first {
        Token::Literal(_) => Some(format!(
            "{}{}",
            first.pattern("/"),
            segment_pattern(rest, false)?
        )),
        Token::Any | Token::OneOf(_) => Some(format!(
            "{}{}",
            first.pattern("/."),
            segment_pattern(rest, false)?
        )),
        Token::Star => {
            let filled = format!("[^/.][^/]*{}", segment_pattern(rest, false)?);
            Some(match segment_pattern(rest, true) {
                Some(empty) => format!("(?:{filled}|{empty})"),
                None => filled,
            })
        }
    }
}

enum Token {
    Star,
    Any,
    OneOf(Class),
    Literal(char),
}

impl Token {
    fn all(segment: &str) -> Vec<Self> {
        let mut tokens = Vec::new();
        let mut rest = segment;
        while let Some((first, after_first)) = split_first_character(rest) {
            if let Some((class, after)) = Class::read(rest) {
                tokens.push(Self::OneOf(class));
                rest = after;
                continue;
            }
            rest = after_first;
            match first {
                '*' => {
                    if !matches!(tokens.last(), Some(Self::Star)) {
                        tokens.push(Self::Star);
                    }
                }
                '?' => tokens.push(Self::Any),
                literal => tokens.push(Self::Literal(literal)),
            }
        }
        tokens
    }

    fn pattern(&self, never: &str) -> String {
        match self {
            Self::Star => format!("[^{never}]*"),
            Self::Any => format!("[^{never}]"),
            Self::OneOf(class) => class.pattern(never),
            Self::Literal(literal) => escape(literal.encode_utf8(&mut [0; 4])),
        }
    }
}

struct Class {
    is_negated: bool,
    ranges: Vec<(char, char)>,
}

impl Class {
    fn read(text: &str) -> Option<(Self, &str)> {
        let inner = text.strip_prefix('[')?;
        let content = inner.strip_prefix('!').unwrap_or(inner);
        let (first, rest) = split_first_character(content)?;
        let (others, after) = rest.split_once(']')?;
        let characters: Vec<char> = std::iter::once(first).chain(others.chars()).collect();
        let mut ranges = Vec::new();
        let mut index = 0;
        while let Some(&start) = characters.get(index) {
            match characters.get(index + 1..index + 3) {
                Some(&['-', last]) => {
                    ranges.push((start, last));
                    index += 3;
                }
                _ => {
                    ranges.push((start, start));
                    index += 1;
                }
            }
        }
        let class = Self {
            is_negated: content.len() < inner.len(),
            ranges,
        };
        Some((class, after))
    }

    fn pattern(&self, never: &str) -> String {
        let ranges: String = self
            .ranges
            .iter()
            .filter(|(start, end)| start <= end)
            .map(|(start, end)| {
                format!(
                    "\\x{{{:x}}}-\\x{{{:x}}}",
                    u32::from(*start),
                    u32::from(*end)
                )
            })
            .collect();
        match (self.is_negated, ranges.is_empty(), never.is_empty()) {
            (true, true, true) => ".".to_owned(),
            (true, ..) => format!("[^{ranges}{never}]"),
            (false, true, _) => "[a&&b]".to_owned(),
            (false, false, true) => format!("[{ranges}]"),
            (false, false, false) => format!("[{ranges}&&[^{never}]]"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Scope, absolute};

    const FILES: [&str; 9] = [
        "Pods/Q/f.swift",
        "a b/f.swift",
        "f.swift",
        "x/.hid/f.swift",
        "x/MyTests.swift",
        "x/f.swift",
        "x/z/f.swift",
        "y/f.swift",
        "é/f.swift",
    ];

    fn accepted(included: &[&str], excluded: &[&str]) -> Vec<&'static str> {
        let root = Path::new("/work/[root]");
        let resolved = |list: &[&str]| -> Vec<String> {
            list.iter().map(|entry| absolute(root, entry)).collect()
        };
        let scope = Scope::new(root, &resolved(included), &resolved(excluded))
            .expect("the patterns are valid");
        FILES
            .into_iter()
            .filter(|file| scope.accepts(Path::new(file)))
            .collect()
    }

    fn check(entry: &str, included: &[&str], excluded: &[&str]) {
        assert_eq!(accepted(&[entry], &[]), included, "included: {entry}");
        let removed: Vec<&str> = FILES
            .into_iter()
            .filter(|file| !accepted(&[], &[entry]).contains(file))
            .collect();
        assert_eq!(removed, excluded, "excluded: {entry}");
    }

    const X: [&str; 4] = [
        "x/.hid/f.swift",
        "x/MyTests.swift",
        "x/f.swift",
        "x/z/f.swift",
    ];

    #[test]
    fn a_path_covers_everything_below_it() {
        for entry in [
            "x",
            "x/",
            "./x",
            "y/../x",
            "x/z/..",
            "/work/[root]/x",
            "x/**",
        ] {
            check(entry, &X, &X);
        }
        check("x/z/f.swift", &["x/z/f.swift"], &["x/z/f.swift"]);
        check("a b", &["a b/f.swift"], &["a b/f.swift"]);
        for entry in ["", ".", "./", "..", "**", "/work"] {
            check(entry, &FILES, &FILES);
        }
        check("nonexistent", &[], &[]);
    }

    #[test]
    fn only_excluded_ignores_case_and_the_first_slash() {
        check("X", &[], &X);
        check("/x", &[], &X);
        check("**/pods/**", &[], &["Pods/Q/f.swift"]);
    }

    #[test]
    fn a_star_crosses_folders_only_in_excluded() {
        check("*.swift", &["f.swift"], &FILES);
        check("*Tests.swift", &[], &["x/MyTests.swift"]);
        check(
            "**/*Tests.swift",
            &["x/MyTests.swift"],
            &["x/MyTests.swift"],
        );
        check("*/z", &["x/z/f.swift"], &["x/z/f.swift"]);
        check("**/z", &["x/z/f.swift"], &["x/z/f.swift"]);
        check("**/f.swift", &all_but_tests(), &all_but_tests());
    }

    fn all_but_tests() -> Vec<&'static str> {
        FILES
            .into_iter()
            .filter(|file| *file != "x/MyTests.swift")
            .collect()
    }

    #[test]
    fn a_wildcard_in_included_skips_hidden_names() {
        check("x/*", &X[1..], &X);
        check("x/?*", &X[1..], &X);
        check("x/.hid", &X[..1], &X[..1]);
        check("x/.h*", &X[..1], &X[..1]);
        check("x/*hid", &[], &X[..1]);
    }

    #[test]
    fn a_wildcard_before_two_stars_includes_nothing() {
        check("*/z/**", &[], &["x/z/f.swift"]);
        check("x**", &X, &X);
        check("x**/z", &["x/z/f.swift"], &["x/z/f.swift"]);
        check("x/**.swift", &[], &X);
    }

    #[test]
    fn braces_are_alternatives_only_next_to_a_wildcard_in_included() {
        check("{x,y}", &[], &[]);
        check("{x,y}/z*", &["x/z/f.swift"], &[]);
        check("{x/{z,q},y}/*", &["x/z/f.swift", "y/f.swift"], &[]);
    }

    #[test]
    fn classes_match_one_character() {
        let both: Vec<&str> = X.into_iter().chain(["y/f.swift"]).collect();
        check("[xy]", &both, &both);
        check("[x-y]", &both, &both);
        check("?", &with("é/f.swift", &both), &with("é/f.swift", &both));
        check(
            "[!x]",
            &["y/f.swift", "é/f.swift"],
            &["y/f.swift", "é/f.swift"],
        );
        check("[z-a]", &[], &[]);
        check("[x", &[], &[]);
    }

    fn with<'a>(last: &'a str, files: &[&'a str]) -> Vec<&'a str> {
        files.iter().copied().chain([last]).collect()
    }

    #[test]
    fn excluded_wins_over_included() {
        assert_eq!(accepted(&["x"], &["x/z"]), X[..3]);
        assert!(accepted(&["x/z"], &["x"]).is_empty());
        assert_eq!(accepted(&["**/z", "y/f.swift"], &["y"]), ["x/z/f.swift"]);
    }

    #[test]
    fn too_many_alternatives_are_an_error() {
        let entry = format!("/{}*", "{a,b}".repeat(20));
        assert!(Scope::new(Path::new("/"), &[entry], &[]).is_err());
    }
}

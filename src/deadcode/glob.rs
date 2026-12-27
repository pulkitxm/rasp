#![expect(
    clippy::excessive_nesting,
    reason = "AST, glob and graph walks mirror nested node shapes"
)]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use fancy_regex::Regex;
use regex::escape;

#[derive(Debug)]
struct Translated {
    base: String,
    pattern: String,
    ending: Option<String>,
    regex: OnceLock<Option<Regex>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Glob(Arc<Translated>);

impl Glob {
    fn known(pattern: &str) -> Self {
        static KNOWN: LazyLock<Mutex<HashMap<String, Glob>>> = LazyLock::new(Mutex::default);
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(glob) = known.get(pattern) {
            return glob.clone();
        }
        let glob = Self(Arc::new(Translated {
            base: beginning(pattern).to_owned(),
            pattern: pattern.to_owned(),
            ending: ending(pattern).map(str::to_owned),
            regex: OnceLock::new(),
        }));
        drop(known.insert(pattern.to_owned(), glob.clone()));
        glob
    }

    fn regex(&self) -> Option<&Regex> {
        let regex = self.0.regex.get_or_init(|| {
            let chars: Vec<char> = self.0.pattern.chars().collect();
            let body = translate(&chars, &mut 0, &[]);
            Regex::new(&format!("^{body}$")).ok()
        });
        regex.as_ref()
    }

    pub(crate) fn is_match(&self, path: &str) -> bool {
        if self.0.base == self.0.pattern {
            return path == self.0.base;
        }
        let Some(rest) = path.strip_prefix(&self.0.base) else {
            return false;
        };
        if let Some(ending) = &self.0.ending {
            let middle = rest.strip_suffix(ending.as_str());
            return middle.is_some_and(|middle| !middle.contains('/'));
        }
        self.is_match_by_regex(path)
    }

    fn is_match_by_regex(&self, path: &str) -> bool {
        self.regex()
            .is_some_and(|regex| regex.is_match(path).unwrap_or(false))
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Patterns {
    include: Vec<Glob>,
    exclude: Vec<Glob>,
}

impl Patterns {
    pub(crate) fn new<S: AsRef<str>>(patterns: &[S]) -> Self {
        let mut set = Self::default();
        for pattern in patterns {
            set.add(pattern.as_ref());
        }
        set
    }

    pub(crate) fn add(&mut self, pattern: &str) {
        let (negated, body) = pattern
            .strip_prefix('!')
            .map_or((false, pattern), |rest| (true, rest));
        let body = body.strip_prefix("./").unwrap_or(body);
        if negated {
            self.exclude.push(Glob::known(body));
        } else {
            self.include.push(Glob::known(body));
        }
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.include.is_empty()
    }

    pub(crate) fn matches(&self, path: &str) -> bool {
        self.include.iter().any(|r| r.is_match(path))
            && !self.exclude.iter().any(|r| r.is_match(path))
    }
}

pub(crate) fn compile(pattern: &str) -> Option<Glob> {
    let glob = Glob::known(pattern);
    (glob.0.ending.is_some() || glob.regex().is_some()).then_some(glob)
}

pub(crate) fn expression(pattern: &str) -> Option<regex::Regex> {
    static KNOWN: LazyLock<Mutex<HashMap<String, Option<regex::Regex>>>> =
        LazyLock::new(Mutex::default);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(regex) = known.get(pattern) {
        return regex.clone();
    }
    let regex = regex::Regex::new(pattern).ok();
    drop(known.insert(pattern.to_owned(), regex.clone()));
    regex
}

fn at(chars: &[char], index: usize) -> Option<char> {
    chars.get(index).copied()
}

#[expect(clippy::too_many_lines, reason = "one match over every glob token")]
fn translate(chars: &[char], index: &mut usize, stops: &[char]) -> String {
    let mut out = String::new();
    while let Some(c) = at(chars, *index) {
        if stops.contains(&c) {
            break;
        }
        let next = at(chars, *index + 1);
        match c {
            '\\' => {
                if let Some(escaped) = next {
                    out.push_str(&escape(&escaped.to_string()));
                    *index += 2;
                } else {
                    *index += 1;
                }
            }
            '*' if next == Some('*') => {
                let starts_segment = *index == 0 || at(chars, *index - 1) == Some('/');
                let after = at(chars, *index + 2);
                if starts_segment && after == Some('/') {
                    out.push_str("(?:.*/)?");
                    *index += 3;
                } else if starts_segment && after.is_none() {
                    if out.ends_with('/') {
                        _ = out.pop();
                        out.push_str("(?:/.*)?");
                    } else {
                        out.push_str(".*");
                    }
                    *index += 2;
                } else {
                    out.push_str("[^/]*");
                    *index += 2;
                }
            }
            '*' | '?' | '+' | '@' | '!' if next == Some('(') => {
                *index += 2;
                let mut alternatives = Vec::new();
                loop {
                    alternatives.push(translate(chars, index, &['|', ')']));
                    match at(chars, *index) {
                        Some('|') => *index += 1,
                        Some(')') => {
                            *index += 1;
                            break;
                        }
                        _ => break,
                    }
                }
                let group = alternatives.join("|");
                match c {
                    '*' => _ = write!(out, "(?:{group})*"),
                    '?' => _ = write!(out, "(?:{group})?"),
                    '+' => _ = write!(out, "(?:{group})+"),
                    '@' => _ = write!(out, "(?:{group})"),
                    _ => {
                        let end = extglob_end(chars, *index, &alternatives);
                        _ = write!(out, "(?!(?:{group}){end})[^/]*");
                    }
                }
            }
            '*' => {
                out.push_str("[^/]*");
                *index += 1;
            }
            '?' => {
                out.push_str("[^/]");
                *index += 1;
            }
            '{' => {
                let save = *index;
                *index += 1;
                let mut alternatives = Vec::new();
                let mut closed = false;
                loop {
                    alternatives.push(translate(chars, index, &[',', '}']));
                    match at(chars, *index) {
                        Some(',') => *index += 1,
                        Some('}') => {
                            *index += 1;
                            closed = true;
                            break;
                        }
                        _ => break,
                    }
                }
                if closed {
                    _ = write!(out, "(?:{})", alternatives.join("|"));
                } else {
                    *index = save + 1;
                    out.push_str("\\{");
                }
            }
            '[' => {
                let mut end = *index + 1;
                if matches!(at(chars, end), Some('!' | '^')) {
                    end += 1;
                }
                if at(chars, end) == Some(']') {
                    end += 1;
                }
                while at(chars, end).is_some_and(|ch| ch != ']') {
                    end += 1;
                }
                if at(chars, end) == Some(']') {
                    out.push('[');
                    let mut inner = *index + 1;
                    if matches!(at(chars, inner), Some('!' | '^')) {
                        out.push('^');
                        inner += 1;
                    }
                    while inner < end {
                        if let Some(ch) = at(chars, inner) {
                            if matches!(ch, '[' | '\\' | '&' | '~') {
                                out.push('\\');
                            }
                            out.push(ch);
                        }
                        inner += 1;
                    }
                    out.push(']');
                    *index = end + 1;
                } else {
                    out.push_str("\\[");
                    *index += 1;
                }
            }
            _ => {
                out.push_str(&escape(&c.to_string()));
                *index += 1;
            }
        }
    }
    out
}

pub(crate) fn absolute(base: &Path, target: &str) -> String {
    let mut out = PathBuf::new();
    for part in base.join(target).components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = out.pop(),
            other => out.push(other),
        }
    }
    out.to_string_lossy().into_owned()
}

fn extglob_end(chars: &[char], index: usize, alternatives: &[String]) -> String {
    let rest = chars.get(index..).unwrap_or_default();
    let extension = rest.first() == Some(&'.')
        && rest.len() > 1
        && !rest.iter().skip(1).any(|c| matches!(c, '\\' | '/' | '.'));
    if extension && alternatives.iter().any(|a| a.contains('*')) {
        format!("{}$", translate(rest, &mut 0, &[]))
    } else if rest.iter().all(|c| *c == ')') {
        "$".to_owned()
    } else {
        String::new()
    }
}

const SPECIAL: [char; 9] = ['*', '?', '{', '[', '(', '!', '+', '@', '\\'];

fn ending(pattern: &str) -> Option<&str> {
    let (_, ending) = pattern.split_once(SPECIAL)?;
    let is_star = pattern.get(beginning(pattern).len()..)?.starts_with('*');
    (is_star && !ending.contains(SPECIAL)).then_some(ending)
}

fn beginning(pattern: &str) -> &str {
    let (plain, rest) = pattern
        .find(SPECIAL)
        .map_or((pattern, ""), |end| pattern.split_at(end));
    if rest.starts_with("**") {
        plain.trim_end_matches('/')
    } else {
        plain
    }
}

pub(crate) fn base_dir(pattern: &str) -> &str {
    let pattern = pattern.strip_prefix("./").unwrap_or(pattern);
    let mut end = 0;
    for (offset, segment) in pattern.split('/').scan(0, |pos, seg| {
        let start = *pos;
        *pos += seg.len() + 1;
        Some((start, seg))
    }) {
        if segment.contains(['*', '?', '{', '[', '(', '!', '+', '@']) {
            break;
        }
        end = offset + segment.len();
    }
    pattern.get(..end).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(pattern: &str, path: &str) -> bool {
        compile(pattern).is_some_and(|r| r.is_match(path))
    }

    #[test]
    fn a_pattern_is_built_once() {
        for pattern in ["once/**/*.ts", "once/[", "once/{a,b}"] {
            let (first, second) = (compile(pattern), compile(pattern));
            assert_eq!(first.is_some(), second.is_some(), "{pattern}");
            assert!(
                first
                    .iter()
                    .zip(&second)
                    .all(|(a, b)| Arc::ptr_eq(&a.0, &b.0)),
                "{pattern}"
            );
        }
    }

    #[test]
    fn one_star_matches_like_its_expression() {
        let mut seed = 7_u64;
        let mut text = |letters: &[char], most: u64| {
            let mut next = |below: u64| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                (seed >> 33) % below
            };
            let length = next(most + 1);
            (0..length)
                .map(|_| letters[usize::try_from(next(letters.len() as u64)).unwrap()])
                .collect::<String>()
        };
        let (mut short, mut same) = (0, 0);
        for _ in 0..3000 {
            let pattern = text(&['a', 'b', '/', '.', '*', '*', '\n', '|', '}', 'é'], 6);
            let Some(glob) = compile(&pattern) else {
                continue;
            };
            short += usize::from(glob.0.ending.is_some());
            for _ in 0..20 {
                let path = text(&['a', 'b', '/', '.', '\n', '|', '}', 'é'], 6);
                let expected = glob.is_match_by_regex(&path);
                assert_eq!(glob.is_match(&path), expected, "{pattern:?} {path:?}");
                same += usize::from(expected);
            }
        }
        assert!(short > 500 && same > 500, "{short} {same}");
    }

    #[test]
    fn picomatch_shapes() {
        assert!(is("**/*.ts", "a.ts"), "root");
        assert!(is("**/*.ts", "a/b/c.ts"), "deep");
        assert!(!is("*.ts", "a/b.ts"), "star stays in segment");
        assert!(is("{,src/}index.ts", "index.ts"), "empty brace");
        assert!(is("{,src/}index.ts", "src/index.ts"), "brace");
        assert!(is("**/*.?(c|m)[jt]s?(x)", "x/y.test.mjs"), "extglob");
        assert!(is("**/*.?(c|m)[jt]s?(x)", "y.tsx"), "extglob optional");
        assert!(
            is("app/{,[(]*[)]/}robots.ts", "app/(site)/robots.ts"),
            "class parens"
        );
        assert!(
            is("**/*.@(mdx|stories.@(mdx|js|tsx))", "a/b.stories.tsx"),
            "nested extglob"
        );
        assert!(is("src/**", "src/a/b.ts"), "trailing globstar");
        assert!(is("{{a,b/},c}x", "b/x"), "nested braces");
        assert!(!is("app/**/page.ts", "apps/page.ts"), "segment boundary");
    }

    #[test]
    fn a_glob_is_compiled_once_and_only_for_a_path_in_its_folder() {
        let name = "one-of-its-own/**/*.{ts,tsx}".to_owned();
        let (first, second) = (
            Patterns::new(std::slice::from_ref(&name)),
            Patterns::new(std::slice::from_ref(&name)),
        );
        let (Some(one), Some(two)) = (first.include.first(), second.include.first()) else {
            panic!("no glob");
        };
        assert!(Arc::ptr_eq(&one.0, &two.0), "shared");
        assert!(!first.matches("elsewhere/a.ts"), "outside");
        assert!(one.0.regex.get().is_none(), "not compiled yet");
        assert!(second.matches("one-of-its-own/a.ts"), "inside");
        assert!(one.0.regex.get().is_some(), "compiled for both");
    }

    #[test]
    fn a_path_is_compared_with_the_beginning_of_a_glob_first() {
        for (pattern, plain) in [
            ("src/**", "src"),
            ("src/**/*.ts", "src"),
            ("src/*.ts", "src/"),
            ("babel.config.{js,cjs}", "babel.config."),
            ("@scope/a.js", ""),
            ("a\\*b", "a"),
            ("package.json", "package.json"),
        ] {
            assert_eq!(beginning(pattern), plain, "{pattern}");
        }
        let glob = Glob::known("settings/first.config.{js,ts}");
        assert!(!glob.is_match("settings/second.config.js"), "other file");
        assert!(glob.0.regex.get().is_none(), "not compiled yet");
        assert!(glob.is_match("settings/first.config.ts"), "its file");
        let exact = Glob::known("settings/exact.config.js");
        assert!(exact.is_match("settings/exact.config.js"), "the name");
        assert!(!exact.is_match("settings/exact.config.jsx"), "longer");
        assert!(exact.0.regex.get().is_none(), "never compiled");
        assert!(is("src/**", "src"), "the folder itself");
        assert!(is("@scope/a.js", "@scope/a.js"), "a plain mark");
    }

    #[test]
    fn negated_extglobs_leave_their_names_out() {
        assert!(is("!(a.css)", "b.css"), "another name");
        assert!(!is("!(a.css)", "a.css"), "the name");
        assert!(is("!(*.min).css", "a.css"), "another extension");
        assert!(!is("!(*.min).css", "a.min.css"), "the extension");
        assert!(is("!(docs)/*.css", "src/a.css"), "another folder");
        assert!(!is("!(docs)/*.css", "docs/a.css"), "the folder");
        assert!(is("*.!(css|less)", "a.scss"), "another ending");
        assert!(!is("*.!(css|less)", "a.less"), "an ending");
    }

    #[test]
    fn base_dirs() {
        assert_eq!(base_dir("src/**/*.ts"), "src", "glob tail");
        assert_eq!(base_dir("a/b/c.ts"), "a/b/c.ts", "plain path");
        assert_eq!(base_dir("**/x"), "", "no base");
    }
}

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use regex::Regex;

pub(super) type Properties<'a> = BTreeMap<&'a str, &'a str>;

#[derive(Debug)]
pub(super) struct EditorConfig {
    dir: PathBuf,
    pub(super) root: bool,
    sections: Vec<Section>,
}

#[derive(Debug)]
struct Section {
    glob: String,
    files: Option<Regex>,
    properties: Vec<(String, String)>,
}

const LONGEST_RANGE: usize = 10_000;

impl EditorConfig {
    pub(super) fn read(file: &Path) -> Option<Self> {
        Self::parse(&crate::engine::read_text(file).ok()?, file.parent()?)
    }

    fn parse(text: &str, dir: &Path) -> Option<Self> {
        let mut config = Self {
            dir: dir.to_path_buf(),
            root: false,
            sections: Vec::new(),
        };
        for line in text.split(['\n', '\r']).map(str::trim) {
            if line.is_empty() || line.starts_with(['#', ';']) {
                continue;
            }
            if line.starts_with('[') {
                let glob = section_name(line)?;
                config.sections.push(Section {
                    glob: glob.to_owned(),
                    files: matcher(glob),
                    properties: Vec::new(),
                });
                continue;
            }
            let (key, value) = line.split_once('=')?;
            let (key, value) = (key.trim_end().to_lowercase(), value.trim_start());
            if let Some(section) = config.sections.last_mut() {
                section.properties.push((key, value.to_owned()));
            } else if key == "root" {
                config.root = value.eq_ignore_ascii_case("true");
            }
        }
        Some(config)
    }
}

pub(super) fn properties<'a>(
    path: &Path,
    configs: impl IntoIterator<Item = &'a EditorConfig>,
) -> Properties<'a> {
    let mut found = Properties::new();
    for config in configs {
        let relative = path.strip_prefix(&config.dir).unwrap_or(path);
        let relative = relative.to_string_lossy();
        let relative = if cfg!(windows) {
            relative.replace('\\', "/").into()
        } else {
            relative
        };
        for section in &config.sections {
            if section
                .files
                .as_ref()
                .is_some_and(|files| files.is_match(&relative))
            {
                found.extend(
                    section
                        .properties
                        .iter()
                        .map(|(key, value)| (key.as_str(), value.as_str())),
                );
            }
        }
    }
    found
}

pub(crate) fn turns_ktlint_off(path: &Path) -> bool {
    std::path::absolute(path)
        .ok()
        .and_then(|path| is_without_ktlint(&path))
        .unwrap_or(false)
}

fn is_without_ktlint(path: &Path) -> Option<bool> {
    let mut configs = Vec::new();
    for dir in path.ancestors().skip(1) {
        let text = match std::fs::read(dir.join(".editorconfig")) {
            Ok(bytes) => String::from_utf8(bytes).ok()?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        let trusted = trusted(dir, text)?;
        if !trusted.matches_alike(&crate::slash::path(path.strip_prefix(dir).ok()?)) {
            return None;
        }
        let is_last = trusted.config.root;
        configs.push(trusted);
        if is_last {
            break;
        }
    }
    let found = properties(path, configs.iter().rev().map(|trusted| &trusted.config));
    let is_off = |key: &str| {
        found
            .get(key)
            .is_some_and(|value| value.eq_ignore_ascii_case("disabled"))
    };
    let is_rule = |key: &str| {
        ["ktlint", "ktlint_standard", "ktlint_experimental"].contains(&key)
            || key.starts_with("ktlint_standard_")
            || key.starts_with("ktlint_experimental_")
    };
    let is_on = |key: &str| {
        (is_rule(key) && !is_off(key))
            || (key.starts_with("ktlint")
                && found
                    .get(key)
                    .is_some_and(|value| value.eq_ignore_ascii_case("enabled")))
    };
    Some((is_off("ktlint") || is_off("ktlint_standard")) && !found.keys().any(|key| is_on(key)))
}

struct Trusted {
    config: EditorConfig,
    inside_a_folder: Vec<(usize, Option<Regex>)>,
}

impl Trusted {
    fn parse(text: &str, dir: &Path) -> Option<Self> {
        let marked = text.strip_prefix('\u{feff}');
        let text = marked.unwrap_or(text);
        let hides_a_section = marked.is_some_and(|text| text.trim_start().starts_with('['));
        if hides_a_section || !text.lines().all(reads_alike) {
            return None;
        }
        let config = EditorConfig::parse(text, dir)?;
        if !config
            .sections
            .iter()
            .all(|section| is_plain(&section.glob))
        {
            return None;
        }
        let inside_a_folder = config
            .sections
            .iter()
            .enumerate()
            .filter_map(|(at, section)| {
                let glob = below_a_folder(&section.glob);
                (glob != section.glob).then(|| (at, matcher(&glob)))
            })
            .collect();
        Some(Self {
            config,
            inside_a_folder,
        })
    }

    fn matches_alike(&self, path: &str) -> bool {
        let is_match =
            |files: Option<&Regex>| files.is_some_and(|files: &Regex| files.is_match(path));
        self.inside_a_folder.iter().all(|(at, inside)| {
            let files = self.config.sections.get(*at);
            is_match(files.and_then(|section| section.files.as_ref())) == is_match(inside.as_ref())
        })
    }
}

type Known = HashMap<PathBuf, (String, Option<Arc<Trusted>>)>;

fn trusted(dir: &Path, text: String) -> Option<Arc<Trusted>> {
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((read, config)) = known.get(dir)
        && *read == text
    {
        return config.clone();
    }
    let config = Trusted::parse(&text, dir).map(Arc::new);
    drop(known.insert(dir.to_path_buf(), (text, config.clone())));
    config
}

fn reads_alike(line: &str) -> bool {
    let trimmed = line.trim_matches(' ');
    if trimmed.starts_with(['#', ';']) {
        return !trimmed.contains(|char: char| char.is_control() && char != '\t');
    }
    line.trim() == trimmed
        && !trimmed.contains(char::is_control)
        && !trimmed.contains(['#', ';'])
        && if trimmed.starts_with('[') {
            trimmed.ends_with(']')
        } else {
            trimmed.is_empty() || trimmed.contains('=')
        }
}

fn is_plain(glob: &str) -> bool {
    let is_anchored = glob.contains('/')
        || glob.starts_with("**")
        || !glob.replace("{**", "").replace(",**", "").contains("**");
    is_anchored
        && !glob.contains(['[', ']', '\\', '!'])
        && !["..", "//", "{/", ",/", "***"]
            .iter()
            .any(|odd| glob.contains(odd))
}

fn below_a_folder(glob: &str) -> String {
    glob.strip_prefix("**/")
        .or_else(|| glob.strip_prefix("/**/"))
        .map_or_else(|| glob.to_owned(), |rest| format!("**/*/{rest}"))
        .replace("{**/", "{**/*/")
        .replace(",**/", ",**/*/")
}

#[expect(
    clippy::expect_used,
    reason = "the patterns are constants exercised by the tests"
)]
fn constant(pattern: &str) -> Regex {
    Regex::new(pattern).expect("the pattern compiles")
}

fn section_name(line: &str) -> Option<&str> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| constant(r"^\[(.*?)\]\s*(?:[#;].*)?$"));
    HEADER.captures(line)?.get(1).map(|name| name.as_str())
}

fn number_range(text: &str) -> Option<String> {
    static RANGE: LazyLock<Regex> = LazyLock::new(|| constant(r"^([+-]?\d+)\.\.([+-]?\d+)$"));
    let found = RANGE.captures(text)?;
    let bound = |at: usize| found.get(at)?.as_str().parse::<i32>().ok();
    let (from, to) = (bound(1)?, bound(2)?);
    let range = from.min(to)..=from.max(to);
    let numbers: Vec<String> = range
        .take(LONGEST_RANGE + 1)
        .map(|number| number.to_string())
        .collect();
    (numbers.len() <= LONGEST_RANGE).then(|| format!("(?:{})", numbers.join("|")))
}

fn matcher(glob: &str) -> Option<Regex> {
    let anywhere = !glob.contains('/');
    let braces = Braces::new(glob);
    let mut pattern = String::from(if anywhere { "^(?:.*/)?" } else { "^" });
    let mut segment_start = true;
    let mut choices = Vec::new();
    let mut rest = glob;
    while let Some(char) = rest.chars().next() {
        let at = glob.len() - rest.len();
        let mut used = char.len_utf8();
        let starts_segment = std::mem::take(&mut segment_start);
        match char {
            '\\' => {
                let escaped = rest.chars().nth(1);
                used += escaped.map_or(0, char::len_utf8);
                push_literal(&mut pattern, escaped.unwrap_or(char));
            }
            '?' => pattern.push_str("[^/]"),
            '*' => {
                used = rest.len() - rest.trim_start_matches('*').len();
                if used == 1 {
                    pattern.push_str("[^/]*");
                } else if starts_segment && rest.get(used..)?.starts_with('/') {
                    used += 1;
                    segment_start = true;
                    pattern.push_str("(?:.*/)?");
                } else {
                    pattern.push_str(".*");
                }
            }
            '[' => match character_class(rest) {
                Some((class, length)) => {
                    used = length;
                    pattern.push_str(&class);
                }
                None => pattern.push_str(r"\["),
            },
            '{' | ',' | '}' => match braces.0.get(&at) {
                Some(Brace::Choice) => match char {
                    '{' => {
                        choices.push(starts_segment);
                        segment_start = starts_segment;
                        pattern.push_str("(?:");
                    }
                    ',' => {
                        segment_start = choices.last().is_some_and(|start| *start);
                        pattern.push('|');
                    }
                    _ => {
                        _ = choices.pop();
                        pattern.push(')');
                    }
                },
                Some(Brace::Range(numbers, length)) => {
                    used = *length;
                    pattern.push_str(numbers);
                }
                None => push_literal(&mut pattern, char),
            },
            '/' => {
                segment_start = true;
                if !starts_segment {
                    pattern.push('/');
                }
            }
            _ => push_literal(&mut pattern, char),
        }
        rest = rest.get(used..)?;
    }
    pattern.push('$');
    regex::RegexBuilder::new(&pattern)
        .dot_matches_new_line(true)
        .build()
        .ok()
}

fn push_literal(pattern: &mut String, char: char) {
    pattern.push_str(&regex::escape(char.encode_utf8(&mut [0; 4])));
}

fn character_class(text: &str) -> Option<(String, usize)> {
    let mut chars = text.char_indices().skip(1).peekable();
    let negated = chars
        .next_if(|(_, char)| matches!(char, '!' | '^'))
        .is_some();
    let mut class = String::from(if negated { "[^/" } else { "[" });
    let mut empty = true;
    while let Some((at, char)) = chars.next() {
        match char {
            '/' => return None,
            ']' if !empty => {
                class.push(']');
                return Some((class, at + 1));
            }
            '-' => class.push('-'),
            '\\' => push_class_char(&mut class, chars.next()?.1),
            _ => push_class_char(&mut class, char),
        }
        empty = false;
    }
    None
}

fn push_class_char(class: &mut String, char: char) {
    if char.is_ascii_punctuation() {
        class.push('\\');
    }
    class.push(char);
}

struct Braces(BTreeMap<usize, Brace>);

enum Brace {
    Choice,
    Range(String, usize),
}

impl Braces {
    fn new(glob: &str) -> Self {
        let mut found = BTreeMap::new();
        let mut open: Vec<Vec<usize>> = Vec::new();
        let mut chars = glob.char_indices();
        while let Some((at, char)) = chars.next() {
            match char {
                '\\' => _ = chars.next(),
                '{' => open.push(vec![at]),
                ',' => {
                    if let Some(marks) = open.last_mut() {
                        marks.push(at);
                    }
                }
                '}' => match open.pop().as_deref() {
                    Some([start]) => {
                        if let Some(numbers) = glob.get(start + 1..at).and_then(number_range) {
                            drop(found.insert(*start, Brace::Range(numbers, at + 1 - start)));
                        }
                    }
                    Some(marks) => {
                        found.extend(marks.iter().chain([&at]).map(|mark| (*mark, Brace::Choice)));
                    }
                    None => {}
                },
                _ => {}
            }
        }
        Self(found)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{EditorConfig, Trusted, properties, turns_ktlint_off};

    #[test]
    fn only_sections_that_every_reader_matches_alike_are_trusted() {
        for (line, path, wanted) in [
            ("[*.kt]", "a.kt", true),
            ("[*.{kt,kts}]", "a/b.kt", true),
            ("[gen/**]", "gen/a.kt", true),
            ("[gen/**/*.kt]", "gen/a.kt", true),
            ("[**/gen/**]", "a/gen/b.kt", true),
            ("[{Makefile,**.mk}]", "a.kt", true),
            ("max_line_length = 100", "a.kt", true),
            ("; note", "a.kt", true),
            ("#\tnote", "a.kt", true),
            ("[**/gen/**]", "gen/b.kt", false),
            ("[/**/a.kt]", "a.kt", false),
            ("[{b/**,**/gen/**}]", "gen/a.kt", false),
            ("[gen**]", "a/gen/b.kt", false),
            ("[{s,x}**]", "a.kt", false),
            ("[{/gen/**,/proto/**}]", "gen/a.kt", false),
            ("[{gen,/build}/**]", "gen/a.kt", false),
            ("[[a].kt]", "a.kt", false),
            ("[/****/{**/a,b}.kt]", "t/a.kt", false),
            ("[{1..3}.kt]", "1.kt", false),
            ("max_line_length 100", "a.kt", false),
            ("root = true # stop", "a.kt", false),
            ("ktlint = disabled\t", "a.kt", false),
            ("ktlint = disabled\u{a0}", "a.kt", false),
            ("\u{a0}[*]", "a.kt", false),
            ("# a\r[*]\rktlint = disabled", "a.kt", false),
            ("\u{feff}[*]", "a.kt", false),
            ("\u{feff}root = true", "a.kt", true),
        ] {
            let config = Trusted::parse(line, Path::new("/p"));
            let is_trusted = config.is_some_and(|config| config.matches_alike(path));
            assert_eq!(is_trusted, wanted, "{line} on {path}");
        }
    }

    #[test]
    fn one_config_answers_for_every_file_and_is_read_again_when_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("gen")).unwrap();
        let (near, deep) = (dir.path().join("a.kt"), dir.path().join("gen/a.kt"));
        let config = dir.path().join(".editorconfig");
        let off = "root = true\n[*]\nktlint = disabled\n";
        std::fs::write(&config, format!("{off}[**/gen/**]\nindent_size = 2\n")).unwrap();
        assert!(turns_ktlint_off(&near));
        assert!(!turns_ktlint_off(&deep));
        std::fs::write(&config, off).unwrap();
        assert!(turns_ktlint_off(&deep));
        std::fs::write(&config, off.replace("disabled", "enabled")).unwrap();
        assert!(!turns_ktlint_off(&near));
    }

    fn matches(section: &str, path: &str) -> bool {
        let config = EditorConfig::parse(&format!("[{section}]\nkey = value\n"), Path::new("/p"));
        !properties(&Path::new("/p").join(path), &config).is_empty()
    }

    #[test]
    fn sections_match_as_in_the_editorconfig_core_tests() {
        for (section, matching, other) in [
            (
                "a*e.c",
                &["ace.c", "ae.c", "abcde.c", "x/ace.c"][..],
                &["a/e.c"][..],
            ),
            (
                "Bar/*",
                &["Bar/foo.txt", "Bar/.editorconfig"],
                &["bat/Bar/foo.txt"],
            ),
            ("tes?.c", &["test.c"], &["tes.c", "testing.c", "tes/.c"]),
            ("[ab].a", &["a.a"], &["c.a"]),
            ("[!ab].b", &["c.b"], &["a.b"]),
            ("[d-g].c", &["f.c"], &["h.c"]),
            ("[!d-g].d", &["h.d"], &["f.d"]),
            ("[-ab].f", &["-.f"], &["c.f"]),
            ("[\\]ab].g", &["].g"], &["c.g"]),
            ("[ab]].g", &["b].g"], &["b.g"]),
            ("ab[e/]cd.i", &["ab[e/]cd.i"], &["ab/cd.i", "abecd.i"]),
            ("ab[/c", &["ab[/c"], &["ab/c"]),
            (
                "*.{py,js,html}",
                &["test.py", "test.js"],
                &["test.pyc", "test.xyz"],
            ),
            ("{single}.b", &["{single}.b"], &["single.b"]),
            ("{}.c", &["{}.c"], &[".c"]),
            ("a{b,c,}.d", &["ab.d", "ac.d", "a.d"], &["a,.d"]),
            ("a{,b,,c,}.e", &["ab.e", "ac.e", "a.e"], &["a,.e"]),
            ("{.f", &["{.f"], &[".f"]),
            (
                "{word,{also},this}.g",
                &["word.g", "{also}.g", "this.g"],
                &["also.g"],
            ),
            ("{{a,b},c}.k", &["a.k", "b.k", "c.k"], &["{a,b}.k"]),
            ("{a,{b,c}}.l", &["a.l", "b.l", "c.l"], &["{b,c}.l"]),
            ("{},b}.h", &["{},b}.h"], &["b.h"]),
            ("{{,b,c{d}.i", &["{{,b,c{d}.i"], &["{.i", "b.i", "c{d.i"]),
            ("{a\\,b,cd}.txt", &["a,b.txt", "cd.txt"], &["a.txt"]),
            ("{e,\\},f}.txt", &["e.txt", "}.txt", "f.txt"], &["e,.txt"]),
            (
                "{some,a{*c,b}[ef]}.j",
                &["some.j", "abe.j", "acf.j", "abcf.j"],
                &["ae.j", "abg.j"],
            ),
            (
                "{3..120}",
                &["3", "15", "60", "120"],
                &["1", "5a", "121", "060"],
            ),
            (
                "{aardvark..antelope}",
                &["{aardvark..antelope}"],
                &["a", "agreement"],
            ),
            (
                "a**z.c",
                &["a/z.c", "amnz.c", "am/nz.c", "a/mn/z.c"],
                &["b/z.c"],
            ),
            (
                "b/**z.c",
                &["b/z.c", "b/mnz.c", "b/mn/z.c"],
                &["bmnz.c", "bm/nz.c"],
            ),
            (
                "c**/z.c",
                &["c/z.c", "cmn/z.c", "c/mn/z.c"],
                &["cmnz.c", "c/mnz.c"],
            ),
            (
                "d/**/z.c",
                &["d/z.c", "d/mn/z.c"],
                &["dmnz.c", "d/mnz.c", "dmn/z.c"],
            ),
            ("/top/of/path", &["top/of/path"], &["not/top/of/path"]),
            ("test\\;.c", &["test;.c"], &["test\\;.c"]),
            (
                "\u{4e2d}\u{6587}.txt",
                &["\u{4e2d}\u{6587}.txt"],
                &["a.txt"],
            ),
            (
                "chapter{1..3}*.md",
                &["chapter2.md", "chapter10.md"],
                &["chapter4.md"],
            ),
            (
                "{/js,/{a,b}/c}/*.js",
                &["js/a.js", "b/c/a.js"],
                &["a.js", "x/js/a.js"],
            ),
            ("{1..999999999}", &[], &["1"]),
        ] {
            for path in matching {
                assert!(matches(section, path), "[{section}] matches {path}");
            }
            for path in other {
                assert!(!matches(section, path), "[{section}] does not match {path}");
            }
        }
    }

    #[test]
    fn lines_read_as_in_the_editorconfig_core_tests() {
        let config = EditorConfig::parse(
            "; a\r\nRoot = TRUE\r\n\r\n  [a.c]  \r\n  Ke Y=Value # kept  \r\nempty =\r\n[*.c] ; b\r\nlast=1",
            Path::new("/p"),
        )
        .unwrap();
        assert!(config.root);
        assert_eq!(
            properties(Path::new("/p/a.c"), [&config])
                .into_iter()
                .collect::<Vec<_>>(),
            [("empty", ""), ("ke y", "Value # kept"), ("last", "1")]
        );
        assert!(EditorConfig::parse("[*]\nindent_size = 4\njunk\n", Path::new("/p")).is_none());
    }

    #[test]
    fn deeply_nested_braces_do_not_overflow_the_stack() {
        let deep = format!("{}a,b{}", "{".repeat(50_000), "}".repeat(50_000));
        assert!(!matches(&deep, "a"));
        assert!(!matches(&"{".repeat(50_000), "a"));
    }
}

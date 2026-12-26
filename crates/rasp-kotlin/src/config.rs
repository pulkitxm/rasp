use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use regex::Regex;

use crate::budget::{Budget, Limits};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CodeStyle {
    #[default]
    KtlintOfficial,
    IntellijIdea,
    AndroidStudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndOfLine {
    Cr,
    Crlf,
    Lf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndentStyle {
    Space,
    Tab,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndentConfig {
    pub style: IndentStyle,
    pub tab_width: usize,
    pub disabled: bool,
    pub indent: String,
}

impl IndentConfig {
    #[must_use]
    pub fn new(style: IndentStyle, tab_width: i64) -> Self {
        let disabled = tab_width <= 0;
        let tab_width = usize::try_from(tab_width).unwrap_or(0);
        let indent = match style {
            _ if disabled => String::new(),
            IndentStyle::Tab => "\t".to_owned(),
            IndentStyle::Space => " ".repeat(tab_width),
        };
        Self {
            style,
            tab_width,
            disabled,
            indent,
        }
    }

    #[must_use]
    pub const fn unexpected_indent_char(&self) -> char {
        match self.style {
            IndentStyle::Space => '\t',
            IndentStyle::Tab => ' ',
        }
    }

    #[must_use]
    pub const fn unexpected_indent_char_description(&self) -> &'static str {
        match self.style {
            IndentStyle::Space => "tab",
            IndentStyle::Tab => "space",
        }
    }

    fn after_last_newline(text: &str) -> &str {
        text.rsplit_once('\n').map_or(text, |(_, last)| last)
    }

    #[must_use]
    pub fn indent_level_from(&self, text: &str) -> usize {
        let indent = Self::after_last_newline(text);
        let width: usize = indent
            .bytes()
            .map(|byte| if byte == b'\t' { self.tab_width } else { 1 })
            .sum();
        width.checked_div(self.tab_width).unwrap_or(0)
    }

    #[must_use]
    pub fn to_normalized_indent(&self, text: &str) -> String {
        match self.style {
            IndentStyle::Space => {
                Self::after_last_newline(text).replace('\t', &" ".repeat(self.tab_width))
            }
            IndentStyle::Tab => "\t".repeat(self.indent_level_from(text)),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Defaults<T> {
    pub invalid: T,
    pub official: T,
    pub intellij: T,
    pub android: T,
}

impl<T: Copy> Defaults<T> {
    pub const fn all(value: T) -> Self {
        Self {
            invalid: value,
            official: value,
            intellij: value,
            android: value,
        }
    }

    pub const fn pick(&self, style: CodeStyle) -> T {
        match style {
            CodeStyle::KtlintOfficial => self.official,
            CodeStyle::IntellijIdea => self.intellij,
            CodeStyle::AndroidStudio => self.android,
        }
    }
}

const COUNTS: [(&str, &str); 4] = [
    (
        "standard:argument-list-wrapping",
        "ktlint_argument_list_wrapping_ignore_when_parameter_count_greater_or_equal_than",
    ),
    (
        "standard:chain-method-continuation",
        "ktlint_chain_method_rule_force_multiline_when_chain_operator_count_greater_or_equal_than",
    ),
    (
        "standard:class-signature",
        "ktlint_class_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than",
    ),
    (
        "standard:function-signature",
        "ktlint_function_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than",
    ),
];

const LARGEST_INDENT: i64 = 100;
pub const MAX_LINE_LENGTH_OFF: usize = i32::MAX as usize;

#[derive(Debug, Clone, Default)]
pub struct Config {
    pub code_style: CodeStyle,
    pub file_path: String,
    pub only: Option<Vec<String>>,
    pub limits: Limits,
    pub(crate) budget: Budget,
    pub(crate) careful: bool,
    pub(crate) every_kind: bool,
    properties: HashMap<String, String>,
    max_line_length_rule_enabled: bool,
}

fn is_unset(value: &str) -> bool {
    value.eq_ignore_ascii_case("unset")
}

fn java_int(value: &str) -> Option<i64> {
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse::<i32>().ok().map(i64::from)
}

fn indent_size(value: &str) -> Option<i64> {
    positive_int(value).filter(|size| *size <= LARGEST_INDENT)
}

fn positive_int(value: &str) -> Option<i64> {
    java_int(value).filter(|value| *value > 0)
}

impl Config {
    #[must_use]
    pub fn from_properties(properties: HashMap<String, String>) -> Self {
        let code_style = properties
            .get("ktlint_code_style")
            .map(|value| value.trim().to_uppercase())
            .and_then(|value| match value.as_str() {
                "ANDROID_STUDIO" => Some(CodeStyle::AndroidStudio),
                "INTELLIJ_IDEA" => Some(CodeStyle::IntellijIdea),
                "KTLINT_OFFICIAL" => Some(CodeStyle::KtlintOfficial),
                _ => None,
            })
            .unwrap_or_default();
        Self {
            code_style,
            file_path: String::new(),
            only: None,
            limits: Limits::default(),
            budget: Budget::default(),
            careful: false,
            every_kind: false,
            properties,
            max_line_length_rule_enabled: false,
        }
    }

    #[must_use]
    pub fn overridden_by(self, overrides: impl IntoIterator<Item = (String, String)>) -> Self {
        let mut overrides = overrides.into_iter().peekable();
        if overrides.peek().is_none() {
            return self;
        }
        let mut properties = self.properties;
        properties.extend(overrides);
        Self::from_properties(properties)
    }

    pub const fn set_max_line_length_rule_enabled(&mut self, enabled: bool) {
        self.max_line_length_rule_enabled = enabled;
    }

    pub(crate) fn without_rule(&self, name: &str) -> Self {
        let mut config = self.clone();
        _ = config
            .properties
            .insert(name.to_owned(), "disabled".to_owned());
        config
    }

    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.properties.contains_key(name)
    }

    #[must_use]
    pub fn property(&self, name: &str) -> Option<&str> {
        self.properties
            .get(name)
            .map(String::as_str)
            .filter(|value| !is_unset(value))
    }

    #[must_use]
    pub fn boolean(&self, name: &str, defaults: Defaults<bool>) -> bool {
        match self.property(name) {
            None => defaults.pick(self.code_style),
            Some(value) if value.eq_ignore_ascii_case("true") => true,
            Some(value) if value.eq_ignore_ascii_case("false") => false,
            Some(_) => defaults.invalid,
        }
    }

    #[must_use]
    pub fn positive_int(&self, name: &str, defaults: &Defaults<usize>) -> usize {
        self.property(name).map_or_else(
            || defaults.pick(self.code_style),
            |value| {
                positive_int(value)
                    .and_then(|value| usize::try_from(value).ok())
                    .unwrap_or(defaults.invalid)
            },
        )
    }

    #[must_use]
    pub fn comma_separated(&self, name: &str) -> Option<Vec<String>> {
        self.property(name).map(|value| {
            let mut seen = HashSet::new();
            value
                .split(',')
                .map(|part| part.trim().to_owned())
                .filter(|part| seen.insert(part.clone()))
                .collect()
        })
    }

    #[must_use]
    pub fn end_of_line(&self) -> EndOfLine {
        match self
            .property("end_of_line")
            .map(str::to_lowercase)
            .as_deref()
        {
            Some("cr") => EndOfLine::Cr,
            Some("crlf") => EndOfLine::Crlf,
            _ => EndOfLine::Lf,
        }
    }

    #[must_use]
    pub fn insert_final_newline(&self) -> bool {
        self.boolean("insert_final_newline", Defaults::all(true))
    }

    #[must_use]
    pub fn indent_style(&self) -> IndentStyle {
        match self
            .property("indent_style")
            .map(str::to_lowercase)
            .as_deref()
        {
            Some("tab") => IndentStyle::Tab,
            _ => IndentStyle::Space,
        }
    }

    #[must_use]
    pub fn indent_config(&self) -> IndentConfig {
        let size = match self.properties.get("indent_size") {
            None => 4,
            Some(value) if is_unset(value) => -1,
            Some(value) => indent_size(value).unwrap_or(4),
        };
        IndentConfig::new(self.indent_style(), size)
    }

    pub(crate) fn invalid_number(
        &self,
        enabled: impl Fn(&str) -> bool,
    ) -> Option<(&'static str, &str, &'static str)> {
        COUNTS
            .into_iter()
            .filter(|(rule, _)| enabled(rule))
            .map(|(_, name)| name)
            .chain(["indent_size"])
            .filter_map(|name| Some((name, self.property(name)?)))
            .find_map(|(name, value)| {
                let (is_valid, wanted) = if name == "indent_size" {
                    let is_valid = value == "tab" || indent_size(value).is_some();
                    (is_valid, "from 1 to 100")
                } else {
                    (positive_int(value).is_some(), "above 0")
                };
                (!is_valid).then_some((name, value, wanted))
            })
    }

    const fn default_max_line_length(&self) -> usize {
        match self.code_style {
            CodeStyle::KtlintOfficial => 140,
            CodeStyle::IntellijIdea => MAX_LINE_LENGTH_OFF,
            CodeStyle::AndroidStudio => 100,
        }
    }

    #[must_use]
    pub fn raw_max_line_length(&self) -> usize {
        match self.property("max_line_length") {
            None => self.default_max_line_length(),
            Some("off" | "-1") => MAX_LINE_LENGTH_OFF,
            Some(value) => positive_int(value)
                .and_then(|value| usize::try_from(value).ok())
                .unwrap_or_else(|| self.default_max_line_length()),
        }
    }

    #[must_use]
    pub fn max_line_length(&self) -> usize {
        if self.max_line_length_rule_enabled {
            self.raw_max_line_length()
        } else {
            MAX_LINE_LENGTH_OFF
        }
    }

    #[must_use]
    pub fn rule_execution(&self, name: &str) -> Option<bool> {
        self.properties
            .get(name)
            .map(|value| value.trim().to_uppercase())
            .and_then(|value| match value.as_str() {
                "ENABLED" => Some(true),
                "DISABLED" => Some(false),
                _ => None,
            })
    }
}

#[derive(Debug)]
struct Glob {
    regex: Option<Regex>,
    ranges: Vec<(i32, i32)>,
    last_segment_only: bool,
}

fn find_char(needle: char, stop: char, pattern: &[char], start: usize) -> Result<usize, usize> {
    let mut escaped = false;
    for (at, current) in pattern.iter().enumerate().skip(start) {
        if *current == stop && !escaped {
            return Err(at);
        }
        if *current == needle && !escaped {
            return Ok(at);
        }
        escaped = *current == '\\' && !escaped;
    }
    Err(pattern.len())
}

fn matching_braces(pattern: &[char]) -> bool {
    let mut open = 0_i64;
    let mut characters = pattern.iter();
    while let Some(character) = characters.next() {
        match character {
            '\\' => _ = characters.next(),
            '{' => open += 1,
            '}' => open -= 1,
            _ => {}
        }
    }
    open == 0
}

fn numeric_range(choice: &[char]) -> Option<(i32, i32)> {
    let text: String = choice.iter().collect();
    let (start, end) = text.split_once("..")?;
    Some((start.parse().ok()?, end.parse().ok()?))
}

fn escape_to_regex(character: char, out: &mut String) {
    if character.is_ascii_punctuation() && !matches!(character, '_' | '-' | '<' | '>') {
        out.push('\\');
    }
    out.push(character);
}

struct GlobWriter<'a> {
    pattern: &'a [char],
    at: usize,
    brace_level: usize,
    matching: bool,
    escaped: bool,
    in_brackets: bool,
    slash: Option<(usize, Result<usize, usize>)>,
    comma: Option<(usize, Result<usize, usize>)>,
}

impl GlobWriter<'_> {
    fn find(
        &self,
        known: Option<(usize, Result<usize, usize>)>,
        needle: char,
        stop: char,
    ) -> (usize, Result<usize, usize>) {
        known
            .filter(|(from, Ok(end) | Err(end))| (*from..=*end).contains(&self.at))
            .unwrap_or_else(|| (self.at, find_char(needle, stop, self.pattern, self.at)))
    }

    fn peek(&self, offset: usize) -> Option<char> {
        self.pattern.get(self.at + offset).copied()
    }

    fn open_bracket(&mut self, out: &mut String) {
        let slash = self.find(self.slash, '/', ']');
        self.slash = Some(slash);
        let seen_slash = slash.1.is_ok();
        if seen_slash || self.escaped {
            out.push_str("\\[");
        } else if matches!(self.peek(0), Some('!' | '^')) {
            self.at += 1;
            out.push_str("[^");
        } else {
            out.push('[');
        }
        self.in_brackets = true;
    }

    fn open_brace(&mut self, ranges: &mut Vec<(i32, i32)>, out: &mut String) {
        let comma = self.find(self.comma, ',', '}');
        self.comma = Some(comma);
        let closing = comma.1.err();
        let only_choice = closing
            .filter(|end| *end < self.pattern.len())
            .and_then(|end| self.pattern.get(self.at..end));
        if let Some(choice) = only_choice {
            if let Some(range) = numeric_range(choice) {
                out.push_str("(\\d+)");
                ranges.push(range);
            } else {
                out.push_str("\\{");
                glob_to_regex(choice, ranges, out);
                out.push_str("\\}");
            }
            self.at += choice.len() + 1;
        } else if self.matching {
            out.push_str("(?:");
            self.brace_level += 1;
        } else {
            out.push_str("\\{");
        }
    }

    fn slash(&mut self, out: &mut String) {
        if self.peek(0) == Some('*') && self.peek(1) == Some('*') && self.peek(2) == Some('/') {
            out.push_str("(?:/|/.*/)");
            self.at += 3;
        } else {
            out.push('/');
        }
    }

    fn step(&mut self, current: char, ranges: &mut Vec<(i32, i32)>, out: &mut String) {
        match current {
            '*' if self.peek(0) == Some('*') => {
                out.push_str(".*");
                self.at += 1;
            }
            '*' => out.push_str("[^/]*"),
            '?' => out.push('.'),
            '[' => self.open_bracket(out),
            ']' | '-' if current == ']' || self.in_brackets => {
                if self.escaped {
                    out.push('\\');
                }
                out.push(current);
                self.in_brackets = current != ']' || self.escaped;
            }
            '{' => self.open_brace(ranges, out),
            ',' if self.brace_level > 0 && !self.escaped => out.push('|'),
            ',' => out.push(','),
            '/' => self.slash(out),
            '}' if self.brace_level > 0 && !self.escaped => {
                out.push(')');
                self.brace_level -= 1;
            }
            '}' => out.push_str("\\}"),
            '\\' => {}
            _ => escape_to_regex(current, out),
        }
        if current == '\\' {
            if self.escaped {
                out.push_str("\\\\");
            }
            self.escaped = !self.escaped;
        } else {
            self.escaped = false;
        }
    }
}

fn glob_to_regex(pattern: &[char], ranges: &mut Vec<(i32, i32)>, out: &mut String) {
    let mut writer = GlobWriter {
        pattern,
        at: 0,
        brace_level: 0,
        matching: matching_braces(pattern),
        escaped: false,
        in_brackets: false,
        slash: None,
        comma: None,
    };
    while let Some(current) = writer.peek(0) {
        writer.at += 1;
        writer.step(current, ranges, out);
    }
}

impl Glob {
    fn new(source: &str) -> Self {
        let source = source.replace("\\#", "#").replace("\\;", ";");
        let last_segment_only = !source.contains('/') && !source.contains("**");
        let pattern: Vec<char> = source
            .strip_prefix('/')
            .unwrap_or(&source)
            .chars()
            .collect();
        let mut ranges = Vec::new();
        let mut regex = String::from("^(?:");
        glob_to_regex(&pattern, &mut ranges, &mut regex);
        regex.push_str(")$");
        Self {
            regex: Regex::new(&regex).ok(),
            ranges,
            last_segment_only,
        }
    }

    fn matches(&self, path: &str) -> bool {
        let subject = if self.last_segment_only {
            path.rsplit('/').next().unwrap_or(path)
        } else {
            path
        };
        let Some(captures) = self
            .regex
            .as_ref()
            .and_then(|regex| regex.captures(subject))
        else {
            return false;
        };
        self.ranges.iter().enumerate().all(|(index, (start, end))| {
            captures.get(index + 1).is_some_and(|group| {
                let number = group.as_str();
                !number.starts_with('0')
                    && number
                        .parse::<i32>()
                        .is_ok_and(|number| (*start..=*end).contains(&number))
            })
        })
    }
}

#[derive(Debug)]
struct Section {
    glob: Glob,
    properties: Vec<(String, String)>,
}

#[derive(Debug, Default)]
struct File {
    root: bool,
    sections: Vec<Section>,
}

fn is_blank(character: char) -> bool {
    character == ' ' || character == '\t'
}

fn read_string(text: &str, before: char) -> Result<&str, String> {
    let invalid = || "expected a valid string character".to_owned();
    let mut last = before;
    for (at, character) in text.char_indices() {
        if (character == ';' || character == '#') && is_blank(last) {
            return text.get(..at).ok_or_else(invalid);
        }
        if character < ' ' {
            return Err(invalid());
        }
        last = character;
    }
    Ok(text)
}

fn apply_defaults(properties: &mut Vec<(String, String)>) {
    let get = |properties: &[(String, String)], name: &str| {
        properties
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    let style = get(properties, "indent_style");
    let mut size = get(properties, "indent_size");
    let mut width = get(properties, "tab_width");
    if style.as_deref() == Some("tab") && size.is_none() {
        size = Some("tab".to_owned());
        set(properties, "indent_size", "tab");
    }
    if let Some(size) = size.as_ref().filter(|size| *size != "tab")
        && width.is_none()
    {
        width = Some(size.clone());
        set(properties, "tab_width", size);
    }
    if size.as_deref() == Some("tab")
        && let Some(width) = width
    {
        set(properties, "indent_size", &width);
    }
}

fn set(properties: &mut Vec<(String, String)>, name: &str, value: &str) {
    match properties.iter_mut().find(|(key, _)| key == name) {
        Some((_, current)) => value.clone_into(current),
        None => properties.push((name.to_owned(), value.to_owned())),
    }
}

impl File {
    fn close(&mut self, glob: Option<Glob>, mut properties: Vec<(String, String)>) {
        match glob {
            Some(glob) => {
                apply_defaults(&mut properties);
                self.sections.push(Section { glob, properties });
            }
            None => {
                if let Some((_, value)) = properties.iter().find(|(name, _)| name == "root") {
                    self.root = value.eq_ignore_ascii_case("true");
                }
            }
        }
    }

    fn parse(text: &str) -> Result<Self, String> {
        let mut file = Self::default();
        let mut glob = None;
        let mut properties = Vec::new();
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for (index, line) in text.split('\n').enumerate() {
            let line = line.split('\r').next().unwrap_or(line);
            let line = line.trim_start_matches(is_blank);
            let fail = |message: &str| format!("line {}: {message}", index + 1);
            if line.is_empty() || line.starts_with(['#', ';', '\u{feff}']) {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                file.close(glob.take(), std::mem::take(&mut properties));
                if !rest.starts_with(']') {
                    glob = Some(Glob::new(section_glob(rest).map_err(|error| fail(&error))?));
                }
                continue;
            }
            let (name, value) = line.split_once(['=', ':']).unwrap_or((line, ""));
            if name.contains(|character: char| character < ' ') {
                return Err(fail("expected a valid string character"));
            }
            if name.len() == line.len() {
                return Err(fail("equals sign missing after property name"));
            }
            let trimmed = value.trim_start_matches(is_blank);
            let before = if trimmed.len() == value.len() {
                '='
            } else {
                ' '
            };
            let value = read_string(trimmed, before).map_err(|error| fail(&error))?;
            let value = value.trim_end_matches(is_blank);
            set(
                &mut properties,
                &name.trim_end_matches(is_blank).to_lowercase(),
                if is_unset(value) { "unset" } else { value },
            );
        }
        file.close(glob, properties);
        Ok(file)
    }
}

fn section_glob(rest: &str) -> Result<&str, String> {
    let header = read_string(rest, '[')?;
    header
        .trim_end_matches(is_blank)
        .strip_suffix(']')
        .ok_or_else(|| "glob pattern not closed".to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigFailure {
    pub path: PathBuf,
    pub message: String,
}

impl std::fmt::Display for ConfigFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

impl std::error::Error for ConfigFailure {}

type Parsed = Result<Option<Arc<File>>, ConfigFailure>;

type Stamp = Option<(Option<SystemTime>, u64)>;

#[derive(Debug, Default)]
pub struct Loader {
    files: Mutex<HashMap<PathBuf, (Stamp, Parsed)>>,
}

fn stamp(path: &Path) -> Stamp {
    std::fs::metadata(path)
        .ok()
        .map(|metadata| (metadata.modified().ok(), metadata.len()))
}

impl Loader {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn file(&self, path: &Path) -> Parsed {
        let stamp = stamp(path);
        let files = || self.files.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((known, file)) = files().get(path)
            && *known == stamp
        {
            return file.clone();
        }
        let fail = |message: String| ConfigFailure {
            path: path.to_path_buf(),
            message,
        };
        let parsed = match rasp_write::once_a_file_is_free(|| std::fs::read(path)) {
            Ok(bytes) => File::parse(&String::from_utf8_lossy(&bytes))
                .map(|file| Some(Arc::new(file)))
                .map_err(fail),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound
                        | io::ErrorKind::NotADirectory
                        | io::ErrorKind::IsADirectory
                ) =>
            {
                Ok(None)
            }
            Err(_) if path.is_dir() => Ok(None),
            Err(error) => Err(fail(error.to_string())),
        };
        _ = files().insert(path.to_path_buf(), (stamp, parsed.clone()));
        parsed
    }

    pub fn load(&self, path: &Path) -> Result<Config, ConfigFailure> {
        let path = std::path::absolute(path).map_err(|error| ConfigFailure {
            path: path.to_path_buf(),
            message: error.to_string(),
        })?;
        let mut configs = Vec::new();
        for dir in path.ancestors().skip(1) {
            if let Some(file) = self.file(&dir.join(".editorconfig"))? {
                let root = file.root;
                configs.push((dir, file));
                if root {
                    break;
                }
            }
        }
        let mut properties = HashMap::new();
        for (dir, file) in configs.iter().rev() {
            let relative = path.strip_prefix(dir).unwrap_or(&path);
            let relative = relative.to_string_lossy().replace('\\', "/");
            for section in &file.sections {
                if section.glob.matches(&relative) {
                    properties.extend(section.properties.iter().cloned());
                }
            }
        }
        Ok(Config::from_properties(properties))
    }
}

#[cfg(test)]
mod tests {
    use super::Glob;

    #[test]
    fn angle_brackets_in_a_section_are_plain_characters() {
        assert!(Glob::new("<A>.kt").matches("<A>.kt"));
        assert!(!Glob::new("<A>.kt").matches("A.kt"));
    }

    #[test]
    fn a_section_of_opening_brackets_is_read_once() {
        let started = std::time::Instant::now();
        for pattern in ["{", "[", "{a", "[{"] {
            assert!(!Glob::new(&pattern.repeat(100_000)).matches("A.kt"));
        }
        for (pattern, path, is_match) in [
            ("{a,b}.kt", "b.kt", true),
            ("{a}.kt", "{a}.kt", true),
            ("{{a,b},c}.kt", "b.kt", true),
            ("[ab]{1..3}.kt", "a2.kt", true),
            ("[ab]{1..3}.kt", "a4.kt", false),
            ("x[a/b].kt", "x[a/b].kt", true),
        ] {
            assert_eq!(Glob::new(pattern).matches(path), is_match, "{pattern}");
        }
        assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
    }
}

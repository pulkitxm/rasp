/*! Ported from `src/tools/rustfmt/src/formatting.rs` and `src/tools/rustfmt/src/lib.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::cell::{Cell, RefCell};
use std::cmp::min;
use std::fmt;
use std::rc::Rc;

use crate::bug;
use crate::comment::{CharClasses, FullCodeCharKind, LineClasses};
use crate::config::{Config, NewlineStyle};
use crate::shape::Indent;
use crate::source_map::SnippetProvider;
use crate::syntax::ast::Crate;
use crate::syntax::parse::parse_crate;
use crate::syntax::session::{Diag, set_edition};
use crate::syntax::symbol::clear_interner;
use crate::utils::{contains_skip, indent_next_line};
use crate::verify::changed_token;
use crate::visitor::FmtVisitor;

const MAX_PASSES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    LineOverflow { found: usize, maximum: usize },
    TrailingWhitespace,
    LostComment,
}

#[derive(Clone, Default)]
pub(crate) struct FormatReport {
    errors: Rc<RefCell<Vec<(usize, ErrorKind)>>>,
    macro_format_failure: Rc<Cell<bool>>,
}

impl FormatReport {
    pub(crate) fn push(&self, line: usize, kind: ErrorKind) {
        self.errors.borrow_mut().push((line, kind));
    }

    pub(crate) fn add_macro_format_failure(&self) {
        self.macro_format_failure.set(true);
    }

    pub(crate) fn state(&self) -> (usize, bool) {
        (self.errors.borrow().len(), self.macro_format_failure.get())
    }

    fn has_unformatted_code(&self) -> bool {
        self.errors
            .borrow()
            .iter()
            .any(|(_, kind)| !matches!(kind, ErrorKind::LineOverflow { .. }))
    }

    fn operational_error(&self) -> Option<(usize, ErrorKind)> {
        self.errors
            .borrow()
            .iter()
            .find(|(_, kind)| *kind != ErrorKind::LostComment)
            .copied()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.line, self.column) {
            (Some(line), Some(column)) => write!(f, "{line}:{column}: {}", self.message),
            (Some(line), None) => write!(f, "{line}: {}", self.message),
            _ => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for Error {}

impl<T: Into<String>> From<T> for Error {
    fn from(message: T) -> Self {
        Self {
            line: None,
            column: None,
            message: message.into(),
        }
    }
}

pub(crate) struct FormattedSnippet {
    pub(crate) snippet: String,
    pub(crate) non_formatted_ranges: Vec<(usize, usize)>,
}

impl FormattedSnippet {
    fn unwrap_code_block(&mut self) {
        for (low, high) in &mut self.non_formatted_ranges {
            *low = low.saturating_sub(1);
            *high = high.saturating_sub(1);
        }
    }

    pub(crate) fn is_line_non_formatted(&self, line: usize) -> bool {
        self.non_formatted_ranges
            .iter()
            .any(|(low, high)| *low <= line && line <= *high)
    }
}

#[expect(clippy::missing_errors_doc, reason = "this code has no comments")]
pub fn format(text: &str, config: &Config) -> Result<String, Error> {
    format_then(text, config, || None)
}

#[doc(hidden)]
pub fn format_without_hidden_failures(text: &str, config: &Config) -> Result<String, Error> {
    format_then(text, config, || {
        bug::hidden().map(|bug| format!("{bug} in a macro or a part of the file"))
    })
}

fn format_then(
    text: &str,
    config: &Config,
    failure: impl Fn() -> Option<String> + Sync,
) -> Result<String, Error> {
    if u32::try_from(text.len()).is_err() {
        return Err("the file is too large to format".to_owned().into());
    }
    bug::run_limited(text.len(), || {
        let formatted = format_until_stable(text, config);
        failure().map_or(formatted, |message| Err(message.into()))
    })
    .unwrap_or_else(|message| Err(message.into()))
}

fn format_until_stable(text: &str, config: &Config) -> Result<String, Error> {
    let mut current = format_checked(text, config)?;
    if current == text {
        return Ok(current);
    }
    for _ in 0..MAX_PASSES {
        let next = format_checked(&current, config).map_err(|error| {
            if bug::is_limit(&error.message) {
                Error::from(error.message)
            } else {
                Error::from(format!("formatting breaks the code: {}", error.message))
            }
        })?;
        if next == current {
            return Ok(current);
        }
        current = next;
    }
    Err("formatting never settles, every run changes the file again".into())
}

#[must_use]
pub fn keeps_code(before: &str, after: &str, config: &Config) -> bool {
    let length = before.len().max(after.len());
    if u32::try_from(length).is_err() {
        return false;
    }
    bug::run_limited(length, || {
        bug::start(length);
        clear_interner();
        set_edition(config.edition());
        let before = SnippetProvider::new(before);
        let after = SnippetProvider::new(after);
        let is_kept = bug::guard(|| {
            parse_crate(after.entire_snippet()).is_ok()
                && changed_token(before.entire_snippet(), after.entire_snippet(), config).is_none()
        });
        is_kept.unwrap_or(false) && bug::stopped().is_none()
    })
    .unwrap_or(false)
}

fn format_checked(text: &str, config: &Config) -> Result<String, Error> {
    let formatted = format_pass(text, config)?;
    if formatted == text {
        return Ok(formatted);
    }
    bug::start(text.len().max(formatted.len()));
    let changed = bug::guard(|| {
        changed_token(
            SnippetProvider::new(text).entire_snippet(),
            &formatted,
            config,
        )
    })
    .map_err(|bug| Error::from(bug.to_string()))?;
    if let Some(reason) = bug::stopped() {
        return Err(reason.into());
    }
    changed.map_or(Ok(formatted), |token| {
        let token: String = token
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(80)
            .collect();
        Err(if token.trim().is_empty() {
            "formatting would change the meaning of a doc comment".into()
        } else {
            format!("formatting would change the meaning of the code at `{token}`").into()
        })
    })
}

fn format_pass(text: &str, config: &Config) -> Result<String, Error> {
    if config.disable_all_formatting() {
        return Ok(text.to_owned());
    }
    if !config.format_generated_files()
        && text
            .lines()
            .take(config.generated_marker_line_search_limit())
            .any(|line| line.contains("@generated"))
    {
        return Ok(text.to_owned());
    }
    bug::start(text.len());
    clear_interner();
    set_edition(config.edition());
    let report = FormatReport::default();
    let result = bug::guard(|| -> Result<String, Error> {
        let snippet_provider = SnippetProvider::new(text);
        let krate = parse_crate(snippet_provider.entire_snippet())
            .map_err(|error| parse_error(&error, &snippet_provider))?;
        if contains_skip(&krate.attrs) {
            return Ok(text.to_owned());
        }
        Ok(format_crate(&krate, &snippet_provider, config, false, &report).snippet)
    });
    if let Some(reason) = bug::stopped() {
        return Err(reason.into());
    }
    let formatted = result.map_err(|bug| Error::from(bug.to_string()))??;
    match report.operational_error() {
        Some((line, kind)) => Err(Error {
            line: Some(line),
            column: None,
            message: match kind {
                ErrorKind::LineOverflow { found, maximum } => {
                    format!("line is {found} wide, more than the maximum width of {maximum}")
                }
                ErrorKind::TrailingWhitespace | ErrorKind::LostComment => {
                    "left behind trailing whitespace".to_owned()
                }
            },
        }),
        None => Ok(formatted),
    }
}

fn parse_error(error: &Diag, snippet_provider: &SnippetProvider) -> Error {
    let start = error.span.lo();
    Error {
        line: Some(snippet_provider.line_of_byte_pos(start)),
        column: Some(snippet_provider.column_of_byte_pos(start)),
        message: error.message.to_string(),
    }
}

fn format_crate(
    krate: &Crate,
    snippet_provider: &SnippetProvider,
    config: &Config,
    is_macro_def: bool,
    report: &FormatReport,
) -> FormattedSnippet {
    let mut visitor = FmtVisitor::new(config, snippet_provider, report.clone());
    visitor.skip_context.update_with_attrs(&krate.attrs);
    visitor.is_macro_def = is_macro_def;
    visitor.last_pos = SnippetProvider::start_pos();
    visitor.skip_empty_lines(snippet_provider.end_pos());
    visitor.format_crate(krate, snippet_provider.end_pos());
    visitor.buffer.push('\n');

    let mut snippet = std::mem::take(&mut visitor.buffer);
    let non_formatted_ranges = visitor.skipped_range.borrow().clone();
    format_lines(&mut snippet, &non_formatted_ranges, config, report);
    apply_newline_style(
        config.newline_style(),
        &mut snippet,
        snippet_provider.entire_snippet(),
    );
    if visitor.macro_rewrite_failure {
        report.add_macro_format_failure();
    }
    FormattedSnippet {
        snippet,
        non_formatted_ranges,
    }
}

fn apply_newline_style(style: NewlineStyle, formatted: &mut String, source: &str) {
    let windows = match style {
        NewlineStyle::Auto => cfg!(windows) && !source.contains('\n'),
        NewlineStyle::Native => cfg!(windows),
        NewlineStyle::Windows => true,
        NewlineStyle::Unix => false,
    };
    if formatted.contains("\r\n") {
        *formatted = formatted.replace("\r\n", "\n");
    }
    if windows {
        *formatted = formatted.replace('\n', "\r\n");
    }
}

pub(crate) fn format_snippet(
    snippet: &str,
    config: &Config,
    is_macro_def: bool,
) -> Option<FormattedSnippet> {
    let mut config = config.clone();
    if is_macro_def {
        config.enter_macro_body();
    }
    bug::guard_part(|| {
        let snippet_provider = SnippetProvider::new(snippet);
        let krate = parse_crate(snippet_provider.entire_snippet()).ok()?;
        if contains_skip(&krate.attrs) {
            return None;
        }
        let report = FormatReport::default();
        let formatted = format_crate(&krate, &snippet_provider, &config, is_macro_def, &report);
        let failed = report.macro_format_failure.get()
            || formatted.snippet.is_empty() && !snippet.is_empty()
            || is_macro_def && report.has_unformatted_code();
        (!failed).then_some(formatted)
    })
    .flatten()
}

pub(crate) fn format_code_block(
    code_snippet: &str,
    config: &Config,
    is_macro_def: bool,
) -> Option<FormattedSnippet> {
    const FN_MAIN_PREFIX: &str = "fn main() {\n";

    fn enclose_in_main_block(s: &str, config: &Config) -> String {
        let indent = Indent::from_width(config, config.tab_spaces());
        let mut result = String::with_capacity(s.len().times(2));
        result.push_str(FN_MAIN_PREFIX);
        let mut need_indent = true;
        for (kind, line) in LineClasses::new(s) {
            if need_indent {
                result.push_str(&indent.to_string(config));
            }
            result.push_str(&line);
            result.push('\n');
            need_indent = indent_next_line(kind, &line, config);
        }
        result.push('}');
        result
    }

    let snippet = enclose_in_main_block(code_snippet, config);
    let mut result = String::with_capacity(snippet.len());
    let mut is_first = true;

    let mut config_with_unix_newline = config.clone();
    config_with_unix_newline.set_newline_style(NewlineStyle::Unix);
    let mut formatted = format_snippet(&snippet, &config_with_unix_newline, is_macro_def)?;
    formatted.unwrap_code_block();

    let block_len = formatted
        .snippet
        .rfind('}')
        .unwrap_or(formatted.snippet.len());
    let block_start = min(FN_MAIN_PREFIX.len(), block_len);

    let mut is_indented = true;
    let indent_str = Indent::from_width(config, config.tab_spaces()).to_string(config);
    for (kind, line) in LineClasses::new(formatted.snippet.get(block_start..block_len)?) {
        if is_first {
            is_first = false;
        } else {
            result.push('\n');
        }
        let trimmed_line = if !is_indented {
            &line
        } else if line.len() > config.max_width() {
            return None;
        } else if line.len() > indent_str.len() && line.starts_with(indent_str.as_ref()) {
            let offset = if config.hard_tabs() {
                1
            } else {
                config.tab_spaces()
            };
            line.get(offset..)?
        } else {
            &line
        };
        result.push_str(trimmed_line);
        is_indented = indent_next_line(kind, &line, config);
    }
    Some(FormattedSnippet {
        snippet: result,
        non_formatted_ranges: formatted.non_formatted_ranges,
    })
}

fn format_lines(
    text: &mut String,
    skipped_range: &[(usize, usize)],
    config: &Config,
    report: &FormatReport,
) {
    if !config.error_on_line_overflow() && !text.lines().any(|line| line.trim_end() != line) {
        let newlines = text
            .bytes()
            .rev()
            .take_while(|byte| matches!(byte, b'\n' | b'\r'))
            .filter(|byte| *byte == b'\n')
            .count();
        text.truncate(text.len().saturating_sub(newlines.saturating_sub(1)));
        return;
    }
    let mut formatter = FormatLines {
        skipped_range,
        has_trailing_whitespace: false,
        whitespace_start: 0,
        line_len: 0,
        cur_line: 1,
        newline_count: 0,
        current_line_contains_string_literal: false,
        config,
        report,
    };
    for (kind, c) in CharClasses::new(text.chars()) {
        match c {
            '\r' => {}
            '\n' => formatter.new_line(kind),
            _ => formatter.char(c, kind),
        }
    }
    let extra_newlines = formatter.newline_count.saturating_sub(1);
    text.truncate(text.len().saturating_sub(extra_newlines));
}

struct FormatLines<'a> {
    skipped_range: &'a [(usize, usize)],
    has_trailing_whitespace: bool,
    whitespace_start: usize,
    line_len: usize,
    cur_line: usize,
    newline_count: usize,
    current_line_contains_string_literal: bool,
    config: &'a Config,
    report: &'a FormatReport,
}

impl FormatLines<'_> {
    fn new_line(&mut self, kind: FullCodeCharKind) {
        let is_unformatted = kind.is_comment() || self.current_line_contains_string_literal;
        let reported =
            (!is_unformatted || self.config.error_on_unformatted()) && !self.is_skipped_line();
        if self.has_trailing_whitespace {
            if reported && !(self.config.in_macro_body() && kind.is_comment()) {
                self.report
                    .push(self.cur_line, ErrorKind::TrailingWhitespace);
            }
            self.line_len = self.whitespace_start;
        }
        let maximum = self.config.max_width();
        if self.line_len > maximum && reported && self.config.error_on_line_overflow() {
            self.report.push(
                self.cur_line,
                ErrorKind::LineOverflow {
                    found: self.line_len,
                    maximum,
                },
            );
        }

        self.line_len = 0;
        self.cur_line = self.cur_line.plus(1);
        self.newline_count = self.newline_count.plus(1);
        self.has_trailing_whitespace = false;
        self.current_line_contains_string_literal = false;
    }

    fn char(&mut self, c: char, kind: FullCodeCharKind) {
        self.newline_count = 0;
        if !c.is_whitespace() {
            self.has_trailing_whitespace = false;
        } else if !self.has_trailing_whitespace {
            self.has_trailing_whitespace = true;
            self.whitespace_start = self.line_len;
        }
        self.line_len = self.line_len.saturating_add(if c == '\t' {
            self.config.tab_spaces()
        } else {
            1
        });
        if kind.is_string() {
            self.current_line_contains_string_literal = true;
        }
    }

    fn is_skipped_line(&self) -> bool {
        self.skipped_range
            .iter()
            .any(|(low, high)| *low <= self.cur_line && self.cur_line <= *high)
    }
}

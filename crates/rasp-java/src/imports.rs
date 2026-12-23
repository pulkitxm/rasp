/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::Style;
use crate::arena::Arena;
use crate::edit::Replacement;
use crate::input::{Tok, TokKind, build_toks};
use crate::text::span;
use crate::text::{is_guava_whitespace, is_identifier_start, line_separator};
use crate::token::{Lexed, SyntaxError};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Static,
    Module,
    Normal,
}

#[derive(Debug)]
struct Import {
    kind: Kind,
    name: String,
    trailing: String,
}

const ANDROID: [&str; 5] = [
    "android.",
    "androidx.",
    "dalvik.",
    "libcore.",
    "com.android.",
];

impl Import {
    fn top_level(&self) -> &str {
        self.name.split('.').next().unwrap_or_default()
    }

    fn is_android(&self) -> bool {
        ANDROID.iter().any(|prefix| self.name.starts_with(prefix))
    }

    fn group(&self) -> u8 {
        if self.is_android() {
            0
        } else if matches!(self.top_level(), "java" | "javax") {
            2
        } else {
            1
        }
    }

    fn compare(&self, other: &Self, style: Style) -> Ordering {
        let group = match style {
            Style::Google => Ordering::Equal,
            Style::Aosp => self.group().cmp(&other.group()),
        };
        self.kind
            .cmp(&other.kind)
            .then(group)
            .then_with(|| self.name.encode_utf16().cmp(other.name.encode_utf16()))
    }

    fn needs_blank_line_after(&self, previous: &Self, style: Style) -> bool {
        self.kind != previous.kind
            || (style == Style::Aosp
                && ((previous.is_android() && !self.is_android())
                    || previous.top_level() != self.top_level()))
    }

    fn has_comment(&self) -> bool {
        !self.trailing.trim_matches(|c| c <= ' ').is_empty()
    }

    fn write(&self, out: &mut String, separator: &str) {
        out.push_str("import ");
        out.push_str(match self.kind {
            Kind::Static => "static ",
            Kind::Module => "module ",
            Kind::Normal => "",
        });
        out.push_str(&self.name);
        out.push(';');
        out.push_str(if self.has_comment() {
            &self.trailing
        } else {
            separator
        });
    }
}

struct Scanner<'s> {
    source: &'s str,
    toks: Arena<Tok>,
    at: usize,
}

impl<'s> Scanner<'s> {
    fn text_at(&self, at: usize) -> &'s str {
        self.toks.find(at).map_or("", |tok| tok.text(self.source))
    }

    fn text(&self) -> &'s str {
        self.text_at(self.at)
    }

    fn is_identifier(&self, at: usize) -> bool {
        self.text_at(at)
            .chars()
            .next()
            .is_some_and(is_identifier_start)
    }

    fn is(&self, kind: TokKind) -> bool {
        self.toks.find(self.at).is_some_and(|tok| tok.kind == kind)
    }

    fn take(&mut self, kind: TokKind, out: &mut String) {
        if self.is(kind) {
            out.push_str(self.text());
            self.at += 1;
        }
    }

    fn skip_spaces(&mut self) {
        if self.is(TokKind::Spaces) {
            self.at += 1;
        }
    }

    fn skip_semicolons(&mut self) {
        while self.text() == ";" {
            self.at += 1;
        }
    }

    fn error(&self, message: &str) -> SyntaxError {
        SyntaxError {
            offset: self.toks.find(self.at).map_or(0, |tok| tok.start),
            message: message.to_owned(),
        }
    }

    fn find_import_or_class(&self, from: usize) -> Option<usize> {
        (from..self.toks.len())
            .find(|at| matches!(self.text_at(*at), "import" | "class" | "interface" | "enum"))
            .filter(|at| self.text_at(*at) == "import")
    }

    fn scan_import(&mut self) -> Result<Import, SyntaxError> {
        self.at += 1;
        self.skip_spaces();
        let kind = match self.text() {
            "static" => Kind::Static,
            "module" if self.text_at(self.at + 1) != "." => Kind::Module,
            _ => Kind::Normal,
        };
        if kind != Kind::Normal {
            self.at += 1;
            self.skip_spaces();
        }
        let name = self.scan_name()?;
        self.skip_spaces();
        if self.text() != ";" {
            return Err(
                self.error("an import with a comment or a line break inside it is not supported")
            );
        }
        self.skip_semicolons();
        let mut trailing = String::new();
        self.take(TokKind::Spaces, &mut trailing);
        self.take(TokKind::Newline, &mut trailing);
        while self.is(TokKind::LineComment) {
            self.take(TokKind::LineComment, &mut trailing);
            self.take(TokKind::Newline, &mut trailing);
        }
        self.skip_semicolons();
        Ok(Import {
            kind,
            name,
            trailing,
        })
    }

    fn scan_name(&mut self) -> Result<String, SyntaxError> {
        let mut name = String::new();
        loop {
            if !self.is_identifier(self.at) {
                return Err(self
                    .error("an import with a comment or a line break inside it is not supported"));
            }
            name.push_str(self.text());
            self.at += 1;
            if self.text() != "." {
                return Ok(name);
            }
            name.push('.');
            self.at += 1;
            if self.text() == "*" {
                name.push('*');
                self.at += 1;
                return Ok(name);
            }
        }
    }
}

pub(crate) fn find(
    source: &str,
    lexed: &Lexed,
    style: Style,
) -> Result<Vec<Replacement>, SyntaxError> {
    let mut scanner = Scanner {
        source,
        toks: build_toks(source, lexed).into(),
        at: 0,
    };
    let Some(first) = scanner.find_import_or_class(0) else {
        return Ok(Vec::new());
    };
    let indented = first > 0 && scanner.toks[first - 1].kind == TokKind::Spaces;
    let start = scanner.toks[first - usize::from(indented)].start as usize;
    scanner.at = first;
    let mut imports: Vec<Import> = Vec::new();
    let mut after_last = first;
    while scanner.text() == "import" {
        imports.push(scanner.scan_import()?);
        after_last = scanner.at;
        while scanner.is(TokKind::Newline) || scanner.is(TokKind::Spaces) {
            scanner.at += 1;
        }
    }
    if let Some(later) = scanner.find_import_or_class(after_last) {
        scanner.at = later;
        return Err(scanner.error("a comment separates the imports, so they cannot be sorted"));
    }
    imports.sort_by(|left, right| left.compare(right, style));
    imports.dedup_by(|current, previous| {
        !current.has_comment() && current.compare(previous, style) == Ordering::Equal
    });
    let separator = line_separator(source);
    let mut text = String::new();
    if start > 0 && !span(source, 0, start).ends_with(['\n', '\r']) {
        text.push_str(separator);
        text.push_str(separator);
    }
    let mut previous = None;
    for import in &imports {
        if previous.is_some_and(|previous| import.needs_blank_line_after(previous, style)) {
            text.push_str(separator);
        }
        import.write(&mut text, separator);
        previous = Some(import);
    }
    let after = scanner.toks[after_last].start as usize;
    let end = source.len()
        - span(source, after, source.len())
            .trim_start_matches(is_guava_whitespace)
            .len();
    if end < source.len() {
        text.push_str(separator);
    }
    if text == span(source, start, end) {
        return Ok(Vec::new());
    }
    Ok(vec![Replacement {
        range: start..end,
        text,
    }])
}

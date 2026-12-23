use std::ops::Range;

use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::templaters::{
    RawFileSlice, TemplateSliceKind, TemplatedFile, TemplatedFileSlice,
};

use super::lexer::{Kind, Lexer, Syntax, Token};

mod commands;
mod gaps;
mod holes;

pub(super) use self::commands::keeps_commands;

const HIDDEN: &str = "/**/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cover {
    source: Range<usize>,
    shown: String,
}

impl Cover {
    fn new(source: Range<usize>, shown: impl Into<String>) -> Self {
        Self {
            source,
            shown: shown.into(),
        }
    }

    fn hiding(source: Range<usize>) -> Self {
        Self::new(source, HIDDEN)
    }
}

#[derive(Debug, Default)]
pub(super) struct Covers {
    spans: Vec<Cover>,
    unread: Vec<Range<usize>>,
    pub(super) holes: bool,
}

impl Covers {
    fn add(&mut self, cover: Cover) {
        if !self.touches(&cover.source) {
            self.spans.push(cover);
        }
    }

    fn touches(&self, span: &Range<usize>) -> bool {
        let mut known = self.spans.iter();
        known.any(|other| other.source.start < span.end && span.start < other.source.end)
    }

    pub(super) fn unread_lines(&self, text: &str) -> Vec<usize> {
        let mut lines: Vec<_> = self
            .unread
            .iter()
            .map(|span| line_of(text, span.start))
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    pub(super) fn show(&self, source: &str, name: &str) -> Option<TemplatedFile> {
        let mut shown = String::with_capacity(source.len());
        let mut slices = Vec::new();
        let mut raws = Vec::new();
        let mut at = 0;
        let mut push = |span: Range<usize>, text: &str, kind| {
            let raw = source.get(span.clone())?;
            if raw.is_empty() {
                return Some(());
            }
            let start = shown.len();
            shown.push_str(text);
            raws.push(RawFileSlice::new(
                raw.to_owned(),
                kind,
                span.start,
                None,
                None,
            ));
            slices.push(TemplatedFileSlice::new(kind, span, start..shown.len()));
            Some(())
        };
        for cover in &self.spans {
            let plain = at..cover.source.start;
            push(
                plain.clone(),
                source.get(plain)?,
                TemplateSliceKind::Literal,
            )?;
            push(
                cover.source.clone(),
                &cover.shown,
                TemplateSliceKind::Templated,
            )?;
            at = cover.source.end;
        }
        push(
            at..source.len(),
            source.get(at..)?,
            TemplateSliceKind::Literal,
        )?;
        TemplatedFile::new(
            source.to_owned(),
            name.to_owned(),
            Some(shown),
            Some(slices),
            Some(raws),
        )
        .ok()
    }
}

fn line_of(text: &str, at: usize) -> usize {
    let head = text.as_bytes().get(..at).unwrap_or_default();
    memchr::memchr_iter(b'\n', head).count() + 1
}

fn lexer(text: &str, dialect: DialectKind) -> impl Iterator<Item = Token<'_>> {
    let syntax = Syntax::readings(dialect, false).into_iter().next();
    syntax
        .into_iter()
        .flat_map(move |syntax| Lexer::new(text, syntax))
}

fn tokens(text: &str, dialect: DialectKind) -> Vec<Token<'_>> {
    lexer(text, dialect)
        .filter(|token| token.kind != Kind::Comment)
        .collect()
}

pub(super) fn covers(text: &str, dialect: DialectKind) -> Option<Covers> {
    let tokens = tokens(text, dialect);
    let mut covers = Covers::default();
    commands::cover(text, &tokens, dialect, &mut covers);
    commands::separate(text, dialect, &mut covers);
    holes::cover(text, &tokens, &mut covers);
    gaps::cover(&tokens, dialect, &mut covers);
    covers.spans.sort_by_key(|cover| cover.source.start);
    (!covers.spans.is_empty()).then_some(covers)
}

const fn span(token: &Token<'_>) -> Range<usize> {
    token.start..token.start + token.text.len()
}

use crate::kinds::{Kind, LangOpts};
use crate::raw_lexer::RawLexer;
use rustc_hash::{FxHashMap, FxHashSet};

struct Call<'a> {
    name: &'a str,
    count: usize,
    limit: usize,
    limit_of_a_body: usize,
    is_defined: bool,
}

#[derive(Default)]
pub(super) struct EndedCalls<'a> {
    ended: FxHashSet<(&'a str, usize)>,
    totals: FxHashMap<&'a str, usize>,
}

impl EndedCalls<'_> {
    pub(super) fn has(&self, name: &str, count: usize, total: usize) -> bool {
        self.totals.get(name) == Some(&total) && self.ended.contains(&(name, count))
    }
}

enum Bracket<'a> {
    Brace,
    Parenthesis(Option<Call<'a>>),
}

#[derive(PartialEq, Eq)]
enum LineKind {
    Code,
    Directive,
    Defines,
}

pub(super) fn ended_by_a_line<'a>(
    text: &'a str,
    lang: LangOpts,
    tab_width: usize,
) -> EndedCalls<'a> {
    let mut calls = EndedCalls::default();
    let mut lexer = RawLexer::new(text, lang);
    let mut open: Vec<Bracket<'a>> = Vec::new();
    let mut line_kind = LineKind::Code;
    let mut name: Option<Call<'a>> = None;
    let mut last: Option<Call<'a>> = None;
    let mut line_start = 0;
    let mut indent = 0;
    let mut own_indent = 0;
    let mut is_deeper = false;
    let mut end = 0;
    let mut starts_line = true;
    loop {
        let token = lexer.lex();
        if token.kind == Kind::Eof {
            return calls;
        }
        let start = token.start as usize;
        let gap = text.get(end..start).unwrap_or_default();
        if let Some(at) = gap.rfind('\n') {
            line_start = end + at + 1;
            starts_line = true;
        }
        end = start + token.len as usize;
        if token.kind == Kind::Comment {
            continue;
        }
        let is_first = std::mem::take(&mut starts_line);
        if is_first {
            let own = width(text.get(line_start..start), tab_width);
            is_deeper = last.as_ref().is_some_and(|call| {
                if token.kind == Kind::LBrace {
                    own >= call.limit_of_a_body
                } else {
                    own >= call.limit
                }
            });
            if !gap
                .trim_end_matches([' ', '\t', '\r', '\n'])
                .ends_with('\\')
            {
                line_kind = LineKind::Code;
            }
            if line_kind == LineKind::Code && !matches!(open.last(), Some(Bracket::Parenthesis(_)))
            {
                indent = own;
            }
            own_indent = own;
        }
        if is_first && token.kind == Kind::Hash {
            line_kind = LineKind::Directive;
        } else if line_kind == LineKind::Code
            && let Some(call) = last.take()
            && is_first
            && !is_deeper
        {
            calls.ended.insert((call.name, call.count));
        }
        let raw = text.get(start..end).unwrap_or_default();
        let before = name.take();
        match token.kind {
            Kind::LParen
                if before
                    .as_ref()
                    .is_some_and(|call| call.is_defined && gap.is_empty()) =>
            {
                open.push(Bracket::Parenthesis(None));
            }
            Kind::LParen => open.push(Bracket::Parenthesis(before.map(|mut call| {
                let total = calls.totals.entry(call.name).or_default();
                *total += 1;
                call.count = *total;
                call
            }))),
            Kind::LBrace => open.push(Bracket::Brace),
            Kind::RBrace => {
                open.pop();
            }
            Kind::RParen => {
                if let Some(Bracket::Parenthesis(call)) =
                    open.pop_if(|bracket| matches!(bracket, Bracket::Parenthesis(_)))
                    && line_kind == LineKind::Code
                {
                    last = call;
                }
            }
            _ if raw.starts_with(|c: char| c.is_alphabetic() || c == '_') => {
                name = Some(Call {
                    name: raw,
                    count: 0,
                    limit: if is_first { own_indent } else { indent + 1 },
                    limit_of_a_body: if is_first { own_indent } else { indent },
                    is_defined: line_kind == LineKind::Defines,
                });
                line_kind = match line_kind {
                    LineKind::Directive if raw == "define" => LineKind::Defines,
                    LineKind::Defines => LineKind::Directive,
                    other => other,
                };
            }
            _ => {}
        }
    }
}

fn width(blank: Option<&str>, tab_width: usize) -> usize {
    let tab = tab_width.max(1);
    blank.unwrap_or_default().chars().fold(0, |width, c| {
        if c == '\t' {
            width + tab - width % tab
        } else {
            width + 1
        }
    })
}

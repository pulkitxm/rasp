/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::ast::{Class, ClassKind, Data, Id};
use crate::edit::Replacement;
use crate::format::Parsed;
use crate::input::Tok;
use crate::ranges::RangeSet;
use crate::text::is_identifier_part;
use crate::text::span;

pub(crate) fn find(parsed: &Parsed<'_>) -> Vec<Replacement> {
    let mut scanner = Scanner {
        parsed,
        source: parsed.source,
        tokens: parsed.input.tokens.iter().map(|token| token.tok).collect(),
        comments: parsed
            .input
            .trivia
            .iter()
            .filter(|tok| tok.is_comment())
            .copied()
            .collect(),
        deletions: RangeSet::default(),
    };
    _ = scanner.tokens.pop();
    parsed.ast.walk(parsed.root, &mut |id, parent| {
        scanner.scan(id, parent);
        true
    });
    scanner
        .deletions
        .as_slice()
        .iter()
        .map(|&(start, end)| {
            let (start, end) = (start as usize, end as usize);
            let joins = |c: Option<char>| c.is_some_and(is_identifier_part);
            let separate = joins(span(parsed.source, 0, start).chars().next_back())
                && joins(span(parsed.source, end, parsed.source.len()).chars().next());
            Replacement {
                range: start..end,
                text: if separate { " " } else { "" }.to_owned(),
            }
        })
        .collect()
}

struct Scanner<'p, 's> {
    parsed: &'p Parsed<'s>,
    source: &'s str,
    tokens: Vec<Tok>,
    comments: Vec<Tok>,
    deletions: RangeSet,
}

impl Scanner<'_, '_> {
    fn scan(&mut self, id: Id, parent: Option<Id>) {
        let parsed = self.parsed;
        let node = &parsed.ast[id];
        match &node.data {
            Data::CompilationUnit { .. } => self.top_level(id),
            Data::Class(class) if class.kind != ClassKind::Implicit => {
                self.class(id, class, parent);
            }
            Data::EmptyStatement => {
                let in_list = parent.is_some_and(|parent| {
                    matches!(
                        parsed.ast[parent].data,
                        Data::Block { .. } | Data::Case { .. }
                    )
                });
                if in_list {
                    self.delete_semicolon(node.start);
                }
            }
            Data::Annotation { ty, args, .. } if args.is_empty() => {
                let type_end = parsed.ast[*ty].end;
                if !self.has_comment(type_end, node.end) {
                    self.deletions.add(type_end, node.end);
                }
            }
            Data::Lambda { params, .. } if params.len() == 1 => self.lambda(node.start),
            _ => {}
        }
    }

    fn lambda(&mut self, start: u32) {
        let first = self.token_at_or_after(start);
        let Some([open, _, close]) = self.tokens.get(first..first + 3) else {
            return;
        };
        let (open, close) = (*open, *close);
        if open.text(self.source) == "("
            && close.text(self.source) == ")"
            && !self.has_comment(open.start, close.end)
        {
            self.deletions.add(open.start, open.end);
            self.deletions.add(close.start, close.end);
        }
    }

    fn token_at_or_after(&self, position: u32) -> usize {
        self.tokens.partition_point(|tok| tok.start < position)
    }

    fn has_comment(&self, start: u32, end: u32) -> bool {
        let at = self.comments.partition_point(|tok| tok.start < start);
        self.comments.get(at).is_some_and(|tok| tok.start < end)
    }

    fn add_span(&self, spans: &mut RangeSet, id: Id) {
        let node = &self.parsed.ast[id];
        spans.add(node.start, node.end);
    }

    fn top_level(&mut self, id: Id) {
        let Data::CompilationUnit {
            package,
            imports,
            types,
            module,
        } = &self.parsed.ast[id].data
        else {
            return;
        };
        let mut spans = RangeSet::default();
        for id in package.iter().chain(module).chain(imports) {
            self.add_span(&mut spans, *id);
        }
        for id in types {
            match &self.parsed.ast[*id].data {
                Data::EmptyStatement => {}
                Data::Class(class) if class.kind == ClassKind::Implicit => {
                    for member in &class.members {
                        self.add_span(&mut spans, *member);
                    }
                }
                _ => self.add_span(&mut spans, *id),
            }
        }
        let end = u32::try_from(self.source.len()).unwrap_or(u32::MAX);
        self.delete_in_gaps(0, end, &spans);
    }

    fn class(&mut self, id: Id, class: &Class<'_>, parent: Option<Id>) {
        let ast = &self.parsed.ast;
        let (start, end) = (ast[id].start, ast[id].end);
        let mut spans = RangeSet::default();
        if let Some(Data::NewClass { args, .. }) = parent.map(|parent| &ast[parent].data) {
            for arg in args {
                self.add_span(&mut spans, *arg);
            }
        }
        let mut last_constant = start;
        let mut first_member = end;
        for member in &class.members {
            self.add_span(&mut spans, *member);
            let node = &ast[*member];
            if matches!(&node.data, Data::Variable(variable) if variable.enum_constant) {
                last_constant = last_constant.max(node.end);
            } else {
                first_member = first_member.min(node.start);
            }
        }
        if class.kind == ClassKind::Enum && !spans.is_empty() {
            let from = self.token_at_or_after(last_constant);
            let semicolon = self
                .tokens
                .iter()
                .skip(from)
                .take_while(|tok| tok.start < first_member)
                .find(|tok| tok.text(self.source) == ";");
            if let Some(semicolon) = semicolon {
                spans.add(semicolon.start, semicolon.end);
            }
        }
        self.delete_in_gaps(start, end, &spans);
    }

    fn delete_in_gaps(&mut self, start: u32, end: u32, spans: &RangeSet) {
        for (from, to) in spans.gaps(start, end) {
            let mut at = self.token_at_or_after(from);
            while let Some(tok) = self.tokens.get(at).filter(|tok| tok.start < to) {
                if tok.text(self.source) == ";" {
                    self.delete_semicolon(tok.start);
                }
                at += 1;
            }
        }
    }

    fn delete_semicolon(&mut self, position: u32) {
        let position = position as usize;
        let blank = |c: char| matches!(c, ' ' | '\t');
        let start = span(self.source, 0, position).trim_end_matches(blank).len();
        let line = span(self.source, 0, start)
            .rfind(['\n', '\r'])
            .map_or(0, |at| at + 1);
        let rest = span(self.source, position + 1, self.source.len());
        let mut end = self.source.len() - rest.trim_start_matches(blank).len();
        let to_u32 = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
        if start == line || self.deletions.encloses(to_u32(line), to_u32(start)) {
            end += crate::text::newline_len_at(self.source, end);
        }
        self.deletions.add(to_u32(start), to_u32(end));
    }
}

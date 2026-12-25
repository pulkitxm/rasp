use std::ops::Range;
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{StringLiteral, TSTemplateLiteralType, TemplateLiteral};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{SourceType, Span};

const SMALL: usize = 1024;
const LARGEST: usize = 1 << 20;
const LONGEST_STATEMENT: usize = 128 << 10;

#[derive(Default)]
struct Strings<'a> {
    text: &'a str,
    found: Vec<Range<usize>>,
}

impl Strings<'_> {
    fn keep(&mut self, span: Span) {
        let range = span.start as usize..span.end as usize;
        let held = self.text.get(range.clone()).unwrap_or("");
        if held.contains(['\n', '\r']) {
            self.found.push(range);
        }
    }
}

impl<'a> Visit<'a> for Strings<'_> {
    fn visit_template_literal(&mut self, literal: &TemplateLiteral<'a>) {
        for part in &literal.quasis {
            self.keep(part.span);
        }
        walk::walk_template_literal(self, literal);
    }

    fn visit_ts_template_literal_type(&mut self, literal: &TSTemplateLiteralType<'a>) {
        for part in &literal.quasis {
            self.keep(part.span);
        }
        walk::walk_ts_template_literal_type(self, literal);
    }

    fn visit_string_literal(&mut self, literal: &StringLiteral<'a>) {
        self.keep(literal.span);
    }
}

pub(super) fn of_script(rel: &str, text: &str) -> Option<Vec<Range<usize>>> {
    if crate::deadcode::is_too_deep(text) || text.len() > LARGEST || has_a_long_statement(text) {
        return None;
    }
    if text.len() <= SMALL {
        return read(rel, text);
    }
    crate::fmt::on_large_stack(|| read(rel, text)).ok()?
}

fn has_a_long_statement(text: &str) -> bool {
    let mut start = 0;
    let ends = memchr::memchr_iter(b';', text.as_bytes()).chain([text.len()]);
    ends.into_iter().any(|end| {
        let is_long = end - start > LONGEST_STATEMENT;
        start = end;
        is_long
    })
}

fn read(rel: &str, text: &str) -> Option<Vec<Range<usize>>> {
    let named = SourceType::from_path(Path::new(rel)).unwrap_or_else(|_| SourceType::jsx());
    let kind = if named.is_typescript() {
        named
    } else {
        SourceType::jsx()
    };
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, kind).parse();
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let mut strings = Strings {
        text,
        found: Vec::new(),
    };
    strings.visit_program(&parsed.program);
    Some(strings.found)
}

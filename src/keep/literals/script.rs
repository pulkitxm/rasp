use std::ops::Range;
use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{StringLiteral, TSTemplateLiteralType, TemplateLiteral};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{SourceType, Span};

const DEEPEST: usize = 1_000;
const LARGEST: usize = 128 << 10;
const SMALLEST_STACK: usize = 16 << 20;
const STACK_FOR_A_BYTE: usize = 4096;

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
    if text.len() > LARGEST || crate::deadcode::is_too_deep(text) || nests_too_deep(text) {
        return None;
    }
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(SMALLEST_STACK + text.len() * STACK_FOR_A_BYTE)
            .spawn_scoped(scope, rasp_crash::carried(|| read(rel, text)))
            .ok()?
            .join()
            .ok()?
    })
}

fn nests_too_deep(text: &str) -> bool {
    let mut depth = 0_usize;
    text.bytes().any(|byte| {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth > DEEPEST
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

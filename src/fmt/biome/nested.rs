use biome_languages::JsFileSource;
use biome_languages::javascript::LanguageVariant;
use oxc_allocator::Allocator;
use oxc_ast::ast::{ConditionalExpression, Expression};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan as _, SourceType};

const MOST_READ_AGAIN: u64 = 32 << 20;

pub(super) fn read_again_too_often(source: JsFileSource, text: &str) -> Option<usize> {
    let most = u64::try_from(text.len()).ok()?;
    let arrows = memchr::memmem::find_iter(text.as_bytes(), b"=>").count();
    let levels = choices_that_may_be_read_twice(text).min(arrows);
    let levels = u32::try_from(levels).unwrap_or(u32::MAX);
    if read_again(most, levels) <= MOST_READ_AGAIN {
        return None;
    }
    let kind = match (source.is_typescript(), source.variant()) {
        (true, LanguageVariant::Jsx) => SourceType::tsx(),
        (true, _) => SourceType::ts(),
        (false, _) => SourceType::jsx(),
    };
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, kind).parse();
    let mut nested = Nested {
        text,
        open: Vec::new(),
        read_again: 0,
        place: None,
    };
    nested.visit_program(&parsed.program);
    nested.place
}

fn read_again(length: u64, levels: u32) -> u64 {
    let times = 1_u64.checked_shl(levels.saturating_add(1));
    length.saturating_mul(times.unwrap_or(u64::MAX))
}

fn choices_that_may_be_read_twice(text: &str) -> usize {
    memchr::memchr_iter(b'?', text.as_bytes())
        .filter(|at| {
            let first = text.get(at + 1..).unwrap_or_default().trim_start();
            first.starts_with(['(', '<', '/']) || first.starts_with("async")
        })
        .count()
}

struct Nested<'t> {
    text: &'t str,
    open: Vec<u32>,
    read_again: u64,
    place: Option<usize>,
}

impl Nested<'_> {
    fn is_read_twice(&self, choice: &ConditionalExpression<'_>) -> bool {
        let first = usize::try_from(choice.consequent.span().start)
            .ok()
            .and_then(|start| self.text.get(start..))
            .unwrap_or_default();
        matches!(choice.alternate, Expression::ArrowFunctionExpression(_))
            && (first.starts_with(['(', '<']) || first.starts_with("async"))
    }
}

impl<'a> Visit<'a> for Nested<'_> {
    fn visit_conditional_expression(&mut self, choice: &ConditionalExpression<'a>) {
        if self.place.is_some() {
            return;
        }
        if !self.is_read_twice(choice) {
            walk::walk_conditional_expression(self, choice);
            return;
        }
        self.visit_expression(&choice.test);
        self.visit_expression(&choice.consequent);
        self.open.push(choice.span.start);
        let levels = u32::try_from(self.open.len()).unwrap_or(u32::MAX);
        let length = u64::from(choice.alternate.span().size());
        let again = read_again(length, levels.saturating_sub(1));
        self.read_again = self.read_again.saturating_add(again);
        if self.read_again > MOST_READ_AGAIN {
            let outer = self
                .open
                .first()
                .and_then(|start| usize::try_from(*start).ok());
            self.place = outer;
        } else {
            self.visit_expression(&choice.alternate);
        }
        _ = self.open.pop();
    }
}

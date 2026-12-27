use oxc_ast::ast::{Program, SwitchStatement};
use oxc_ast_visit::{Visit, walk};
use oxc_diagnostics::OxcDiagnostic;

const MOST_CASES: usize = 10_000;

pub(super) fn too_many_cases(text: &[u8], program: &Program) -> Option<OxcDiagnostic> {
    if text.len() <= MOST_CASES || memchr::memmem::find_iter(text, b"case").count() <= MOST_CASES {
        return None;
    }
    let mut switches = Switches::default();
    switches.visit_program(program);
    let (_, span) = switches.largest;
    (switches.edges > MOST_CASES * MOST_CASES).then(|| {
        OxcDiagnostic::error("too many cases in `switch` statements, too large to lint")
            .with_label(span)
    })
}

#[derive(Default)]
struct Switches {
    edges: usize,
    largest: (usize, oxc_span::Span),
}

impl<'a> Visit<'a> for Switches {
    fn visit_switch_statement(&mut self, switch: &SwitchStatement<'a>) {
        let cases = switch.cases.len();
        self.edges = self.edges.saturating_add(cases.saturating_mul(cases));
        if cases > self.largest.0 {
            self.largest = (cases, oxc_span::Span::empty(switch.span.start));
        }
        walk::walk_switch_statement(self, switch);
    }
}

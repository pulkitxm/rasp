use oxc_ast::ast::{Program, SwitchStatement};
use oxc_ast_visit::{Visit, walk};
use oxc_diagnostics::OxcDiagnostic;

/// The control flow graph has an edge from each case of a `switch` to all cases after it.
/// A file whose graph would have more edges than one `switch` with this many cases is reported,
/// because the graph would need gigabytes of memory.
const MOST_CASES: usize = 10_000;

/// Report `program`, whose source is `text`, if its `switch` statements are too large to lint.
pub(super) fn too_many_cases(text: &[u8], program: &Program) -> Option<OxcDiagnostic> {
    if text.len() <= MOST_CASES || memchr::memmem::find_iter(text, b"case").count() <= MOST_CASES {
        return None;
    }
    let mut switches = Switches::default();
    switches.visit_program(program);
    let (_, span) = switches.largest;
    (switches.edges > MOST_CASES * MOST_CASES).then(|| {
        OxcDiagnostic::error(format!(
            "switch statements with more than {MOST_CASES} cases, too large to lint"
        ))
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

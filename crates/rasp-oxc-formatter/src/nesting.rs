use oxc_ast::{
    AstKind,
    ast::{BinaryOperator, Program},
};
use oxc_ast_visit::Visit;

const MAX_NESTING: usize = 10_000;

#[derive(Default)]
struct Nesting {
    open: usize,
    deepest: usize,
}

impl<'a> Visit<'a> for Nesting {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        if grows(kind) {
            self.open += 1;
            self.deepest = self.deepest.max(self.open);
        }
    }

    fn leave_node(&mut self, kind: AstKind<'a>) {
        if grows(kind) {
            self.open -= 1;
        }
    }
}

fn grows(kind: AstKind<'_>) -> bool {
    if let AstKind::BinaryExpression(binary) = kind {
        return binary.operator == BinaryOperator::Exponential;
    }
    !matches!(
        kind,
        AstKind::LogicalExpression(_)
            | AstKind::StaticMemberExpression(_)
            | AstKind::ComputedMemberExpression(_)
            | AstKind::CallExpression(_)
            | AstKind::TSNonNullExpression(_)
            | AstKind::ChainExpression(_)
            | AstKind::IfStatement(_)
    )
}

pub fn too_deep(program: &Program<'_>) -> Option<String> {
    if program.source_text.len() < MAX_NESTING {
        return None;
    }
    let mut nesting = Nesting::default();
    nesting.visit_program(program);
    (nesting.deepest > MAX_NESTING)
        .then(|| format!("nested more than {MAX_NESTING} levels deep, too deep to format"))
}

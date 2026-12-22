use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockSyntax, FunctionDeclSyntax, InitializerDeclSyntax, Syntax, SyntaxKind, SyntaxNode,
};

pub const RULE: Rule = Rule::warning("cyclomatic_complexity", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(10, Some(20));
    let ignores_cases = options.bool("ignores_case_statements", false);
    let mut check_body = |body: Option<CodeBlockSyntax<'_>>, position| {
        let Some(body) = body else { return };
        let mut count = Count::default();
        count.add(body.syntax());
        let complexity = if ignores_cases {
            count.branches
        } else {
            (count.branches + count.cases).saturating_sub(count.fallthroughs)
        };
        if let Some((severity, _)) = levels.severity_above(complexity) {
            let limit = levels.warning;
            report.at_with(
                position,
                severity,
                format!(
                    "Function should have complexity {limit} or less; currently complexity is {complexity}"
                ),
            );
        }
    };
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        check_body(function.body(), function.func_keyword().start_position());
    }
    for initializer in file.nodes::<InitializerDeclSyntax<'_>>() {
        check_body(
            initializer.body(),
            initializer.init_keyword().start_position(),
        );
    }
}

#[derive(Default)]
struct Count {
    branches: usize,
    cases: usize,
    fallthroughs: usize,
}

impl Count {
    fn add(&mut self, node: Syntax<'_>) {
        for child in node.children() {
            match child.kind() {
                SyntaxKind::FunctionDecl | SyntaxKind::InitializerDecl => continue,
                SyntaxKind::CatchClause
                | SyntaxKind::ForStmt
                | SyntaxKind::GuardStmt
                | SyntaxKind::IfExpr
                | SyntaxKind::RepeatStmt
                | SyntaxKind::WhileStmt => self.branches += 1,
                SyntaxKind::SwitchCase => self.cases += 1,
                SyntaxKind::FallThroughStmt => self.fallthroughs += 1,
                _ => {}
            }
            self.add(child);
        }
    }
}

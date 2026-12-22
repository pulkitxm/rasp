use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockSyntax, DeclModifierSyntax, FunctionDeclSyntax, InitializerDeclSyntax, Keyword,
    Syntax, SyntaxCollection, SyntaxKind, SyntaxNode,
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
        check_body(function.body(), position_of(function));
    }
    for initializer in file.nodes::<InitializerDeclSyntax<'_>>() {
        check_body(
            initializer.body(),
            initializer.init_keyword().start_position(),
        );
    }
}

fn position_of(function: FunctionDeclSyntax<'_>) -> usize {
    function
        .modifiers()
        .iter()
        .map(DeclModifierSyntax::name)
        .find(|name| matches!(name.keyword(), Some(Keyword::Static | Keyword::Class)))
        .unwrap_or(function.func_keyword())
        .start_position()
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

#[cfg(test)]
mod tests {
    use crate::lint::tests::findings;

    fn found(options: &str, source: &str) -> Vec<String> {
        findings("cyclomatic_complexity", options, source)
    }

    #[test]
    fn a_type_method_is_found_at_its_static_modifier() {
        let source = "class A { private static func b() { if c {} }; class func d() { if e {} } }";
        assert_eq!(found("warning: 0", source), ["1:19", "1:48"]);
    }

    #[test]
    fn fallthrough_only_counts_with_cases() {
        let source = "func a() { switch b { case 1: fallthrough; case 2: if c {} } }";
        assert_eq!(found("warning: 1", source).len(), 1);
        assert!(found("warning: 1\nignores_case_statements: true", source).is_empty());
    }
}

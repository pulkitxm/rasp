use super::Rule;
use crate::lint::attributes::has_attribute;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::quick::{called_name, can_contain_specs};
use crate::lint::report::Report;
use crate::syntax::{
    AssignmentExprSyntax, ClosureExprSyntax, CodeBlockItemSyntax, DeclReferenceExprSyntax,
    FunctionCallExprSyntax, FunctionDeclSyntax, InitializerClauseSyntax, MemberAccessExprSyntax,
    PatternBindingSyntax, SequenceExprSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxVisitor,
    VariableDeclSyntax, VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("quick_discouraged_call", check).opt_in();

const GROUPS: &[&str] = &[
    "context",
    "describe",
    "fcontext",
    "fdescribe",
    "sharedExamples",
    "xcontext",
    "xdescribe",
];

const OTHERS: [&str; 13] = [
    "afterEach",
    "afterSuite",
    "aroundEach",
    "beforeEach",
    "beforeSuite",
    "fit",
    "fitBehavesLike",
    "it",
    "itBehavesLike",
    "justBeforeEach",
    "pending",
    "xit",
    "xitBehavesLike",
];

struct Visitor<'s, 'r, 'f> {
    report: &'s mut Report<'r, 'f>,
    open: Vec<bool>,
}

impl Visitor<'_, '_, '_> {
    fn open_group<'a>(&self, statement: Syntax<'a>) -> Option<&'a str> {
        enclosing_group(statement).filter(|_| self.open.last() == Some(&true))
    }

    fn report(&mut self, node: Syntax<'_>, group: &str) {
        self.report.at(
            node.start_position(),
            format!("Discouraged call inside a '{group}' block"),
        );
    }

    fn visit_variable(&mut self, variable: VariableDeclSyntax<'_>) {
        if has_attribute(variable.attributes(), "TestState") {
            return;
        }
        let Some(group) = self.open_group(*variable) else {
            return;
        };
        let values = variable
            .bindings()
            .iter()
            .filter_map(PatternBindingSyntax::initializer)
            .map(InitializerClauseSyntax::value);
        for value in values.filter(|value| contains_call(**value)) {
            self.report(*value, group);
        }
    }

    fn visit_sequence(&mut self, sequence: SequenceExprSyntax<'_>) -> VisitorContinueKind {
        if let Some(call) = assigned_call(sequence)
            && let Some(group) = self.open_group(*sequence)
        {
            self.report(*call, group);
            return VisitorContinueKind::SkipChildren;
        }
        VisitorContinueKind::VisitChildren
    }

    fn visit_call(&mut self, call: FunctionCallExprSyntax<'_>) -> VisitorContinueKind {
        if is_quick_call(call) {
            if call.trailing_closure().is_none() {
                return VisitorContinueKind::SkipChildren;
            }
            self.open.push(true);
            return VisitorContinueKind::VisitChildren;
        }
        if let Some(group) = self.open_group(*call) {
            self.report(*call, group);
            self.open.fill(false);
            return VisitorContinueKind::SkipChildren;
        }
        VisitorContinueKind::VisitChildren
    }
}

impl<'a> SyntaxVisitor<'a> for Visitor<'_, '_, '_> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if let Some(variable) = node.as_::<VariableDeclSyntax<'_>>() {
            self.visit_variable(variable);
        }
        if !is_searched(node) {
            return VisitorContinueKind::SkipChildren;
        }
        if let Some(sequence) = node.as_::<SequenceExprSyntax<'_>>() {
            return self.visit_sequence(sequence);
        }
        node.as_::<FunctionCallExprSyntax<'_>>()
            .map_or(VisitorContinueKind::VisitChildren, |call| {
                self.visit_call(call)
            })
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        let is_block = node
            .as_::<FunctionCallExprSyntax<'_>>()
            .is_some_and(|call| is_quick_call(call) && call.trailing_closure().is_some());
        if is_block {
            self.open.pop();
        }
    }
}

fn is_searched(node: Syntax<'_>) -> bool {
    if node.kind() == SyntaxKind::IfConfigDecl {
        return node
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::CodeBlockItem);
    }
    let returns_value = node
        .as_::<FunctionDeclSyntax<'_>>()
        .is_some_and(|function| function.signature().return_clause().is_some());
    !returns_value && can_contain_specs(node)
}

fn is_quick_call(call: FunctionCallExprSyntax<'_>) -> bool {
    called_name(call).is_some_and(|name| GROUPS.contains(&name) || OTHERS.contains(&name))
}

fn enclosing_group(node: Syntax<'_>) -> Option<&str> {
    node.parent()?.as_::<CodeBlockItemSyntax<'_>>()?;
    let closure = node
        .ancestors()
        .find(|node| {
            !matches!(
                node.kind(),
                SyntaxKind::CodeBlockItem
                    | SyntaxKind::CodeBlockItemList
                    | SyntaxKind::IfConfigClause
                    | SyntaxKind::IfConfigClauseList
                    | SyntaxKind::IfConfigDecl
            )
        })?
        .as_::<ClosureExprSyntax<'_>>()?;
    let call = closure.parent()?.as_::<FunctionCallExprSyntax<'_>>()?;
    let name = called_name(call)?;
    let is_body = call.trailing_closure() == Some(closure);
    (is_body && GROUPS.contains(&name)).then_some(name)
}

fn assigned_call(sequence: SequenceExprSyntax<'_>) -> Option<FunctionCallExprSyntax<'_>> {
    let mut elements = sequence.elements().iter();
    let target = elements.next()?;
    elements.next()?.as_::<AssignmentExprSyntax<'_>>()?;
    let call = elements.next()?.as_::<FunctionCallExprSyntax<'_>>()?;
    let is_name =
        target.is::<DeclReferenceExprSyntax<'_>>() || target.is::<MemberAccessExprSyntax<'_>>();
    (is_name && elements.next().is_none()).then_some(call)
}

fn contains_call(node: Syntax<'_>) -> bool {
    node.is::<FunctionCallExprSyntax<'_>>() || node.children().any(contains_call)
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let has_group = file
        .nodes::<FunctionCallExprSyntax<'_>>()
        .any(|call| called_name(call).is_some_and(|name| GROUPS.contains(&name)));
    if !has_group {
        return;
    }
    let mut visitor = Visitor {
        report,
        open: Vec::new(),
    };
    walk(&mut visitor, *file.root);
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "quick_discouraged_call";

    #[test]
    fn the_first_statement_with_a_call_ends_the_search() {
        assert_eq!(
            positions(RULE, "describe { a(); b(); let c = d() }\n"),
            [(1, 12)]
        );
        assert_eq!(
            positions(RULE, "describe { let a = b(); c = d(); e(); f() }\n"),
            [(1, 20), (1, 29), (1, 34)]
        );
    }

    #[test]
    fn a_finding_ends_the_search_in_outer_blocks() {
        assert_eq!(
            positions(RULE, "describe { context { a() }; b() }\n"),
            [(1, 22)]
        );
        assert_eq!(positions(RULE, "describe { it { a() }; b() }\n"), [(1, 24)]);
    }

    #[test]
    fn values_of_variables_count_as_a_whole() {
        assert_eq!(
            positions(RULE, "describe { let a = 1, b = { c() } }\n"),
            [(1, 27)]
        );
    }

    #[test]
    fn states_of_tests_are_allowed() {
        assert_eq!(
            positions(
                RULE,
                "describe { @TestState var a = b(); @C var d = e() }\n"
            ),
            [(1, 47)]
        );
    }

    #[test]
    fn nested_expressions_are_allowed() {
        assert!(positions(RULE, "describe { try a(); if b() { c() } }\n").is_empty());
    }

    #[test]
    fn functions_outside_specs_are_allowed() {
        assert!(positions(RULE, "func a() { describe { b() } }\n").is_empty());
        assert!(positions(RULE, "func spec() -> A { describe { b() } }\n").is_empty());
        assert_eq!(
            positions(RULE, "func spec() { describe { b() } }\n"),
            [(1, 26)]
        );
    }
}

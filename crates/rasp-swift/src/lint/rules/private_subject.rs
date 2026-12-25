use super::Rule;
use crate::lint::attributes::has_private_modifier;
use crate::lint::declarations::is_type_member;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, FunctionCallExprSyntax, GenericSpecializationExprSyntax,
    IdentifierPatternSyntax, IdentifierTypeSyntax, PatternBindingSyntax, Syntax, SyntaxCollection,
    SyntaxKind, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("private_subject", check).opt_in();

const SUBJECTS: [&str; 2] = ["CurrentValueSubject", "PassthroughSubject"];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if has_private_modifier(variable.modifiers())
            || is_type_member(variable.modifiers())
            || variable.ancestors().any(hides_variables)
        {
            continue;
        }
        for binding in variable.bindings().iter() {
            if binding.pattern().is::<IdentifierPatternSyntax<'_>>() && is_subject(binding) {
                report.at(
                    binding.pattern().start_position(),
                    "Combine Subject should be private",
                );
            }
        }
    }
}

fn hides_variables(node: Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::FunctionDecl
            | SyntaxKind::InitializerDecl
            | SyntaxKind::SubscriptDecl
            | SyntaxKind::VariableDecl
    )
}

fn is_subject(binding: PatternBindingSyntax<'_>) -> bool {
    has_subject_type(binding) || creates_subject(binding) == Some(true)
}

fn has_subject_type(binding: PatternBindingSyntax<'_>) -> bool {
    binding
        .type_annotation()
        .and_then(|annotation| annotation.type_().as_::<IdentifierTypeSyntax<'_>>())
        .is_some_and(|type_| SUBJECTS.contains(&type_.name().text()))
}

fn creates_subject(binding: PatternBindingSyntax<'_>) -> Option<bool> {
    let call = binding
        .initializer()?
        .value()
        .as_::<FunctionCallExprSyntax<'_>>()?;
    let called = call
        .called_expression()
        .as_::<GenericSpecializationExprSyntax<'_>>()?
        .expression()
        .as_::<DeclReferenceExprSyntax<'_>>()?;
    Some(SUBJECTS.contains(&called.base_name().text()))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "private_subject";

    #[test]
    fn a_created_subject_needs_generic_arguments() {
        let source = "let a = PassthroughSubject()\nlet b = PassthroughSubject<C, D>()\n";
        assert_eq!(positions(RULE, source), [(2, 5)]);
    }

    #[test]
    fn local_and_static_subjects_are_allowed() {
        for source in [
            "class A { static let b = PassthroughSubject<C, D>() }\n",
            "let a = { let b = PassthroughSubject<C, D>() }\n",
            "init() { let b = PassthroughSubject<C, D>() }\n",
        ] {
            assert!(positions(RULE, source).is_empty());
        }
    }
}

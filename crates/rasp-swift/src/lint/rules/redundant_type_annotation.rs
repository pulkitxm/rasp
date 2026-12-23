use super::Rule;
use crate::lint::attributes::has_attribute;
use crate::lint::declarations::declares_type;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ExprSyntax, ForceUnwrapExprSyntax, FunctionCallExprSyntax, GenericSpecializationExprSyntax,
    MemberAccessExprSyntax, OptionalBindingConditionSyntax, PatternBindingSyntax, SyntaxKind,
    TypeAnnotationSyntax, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("redundant_type_annotation", check).opt_in();

const REASON: &str = "Variables should not have redundant type annotation";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let ignored_attributes = options
        .strings("ignore_attributes")
        .unwrap_or_else(|| vec!["IBInspectable".to_owned()]);
    let ignores_properties = options.bool("ignore_properties", false);
    let checks_literals = options.bool("consider_default_literal_types_redundant", false);
    for binding in file.nodes::<PatternBindingSyntax<'_>>() {
        let (Some(annotation), Some(initializer)) =
            (binding.type_annotation(), binding.initializer())
        else {
            continue;
        };
        let is_ignored = declaration(binding).is_some_and(|variable| {
            ignores_properties && is_property(variable)
                || ignored_attributes
                    .iter()
                    .any(|name| has_attribute(variable.attributes(), name))
        });
        if !is_ignored {
            check_annotation(
                file,
                annotation,
                initializer.value(),
                checks_literals,
                report,
            );
        }
    }
    for binding in file.nodes::<OptionalBindingConditionSyntax<'_>>() {
        if let (Some(annotation), Some(initializer)) =
            (binding.type_annotation(), binding.initializer())
        {
            check_annotation(
                file,
                annotation,
                initializer.value(),
                checks_literals,
                report,
            );
        }
    }
}

fn check_annotation(
    file: &File<'_>,
    annotation: TypeAnnotationSyntax<'_>,
    value: ExprSyntax<'_>,
    checks_literals: bool,
    report: &mut Report<'_, '_>,
) {
    let type_name = file.text(*annotation.type_());
    let is_redundant = accesses(file, without_unwraps(value), type_name)
        || checks_literals && default_literal_type(value) == Some(type_name);
    if !is_redundant {
        return;
    }
    let start = annotation.start_position();
    let end = annotation.end_position_before_trailing_trivia();
    report.at(start, REASON);
    let is_literal = checks_literals
        && default_literal_type(value) == Some(type_name)
        && !declares_type(file, |name| name.ends_with("LiteralType"));
    if (is_literal || constructs(file, without_unwraps(value), type_name))
        && file.comments_between(start, end).is_empty()
    {
        report.edit(start, start..end, "");
    }
}

fn constructs(file: &File<'_>, value: ExprSyntax<'_>, type_name: &str) -> bool {
    value
        .as_::<FunctionCallExprSyntax<'_>>()
        .is_some_and(|call| file.text(*call.called_expression()) == type_name)
}

fn declaration(binding: PatternBindingSyntax<'_>) -> Option<VariableDeclSyntax<'_>> {
    binding.parent()?.parent()?.as_()
}

fn is_property(variable: VariableDeclSyntax<'_>) -> bool {
    variable
        .parent()
        .is_some_and(|parent| parent.kind() == SyntaxKind::MemberBlockItem)
}

fn without_unwraps(mut value: ExprSyntax<'_>) -> ExprSyntax<'_> {
    while let Some(unwrap) = value.as_::<ForceUnwrapExprSyntax<'_>>() {
        value = unwrap.expression();
    }
    value
}

fn accesses(file: &File<'_>, mut value: ExprSyntax<'_>, type_name: &str) -> bool {
    loop {
        if let Some(call) = value.as_::<FunctionCallExprSyntax<'_>>() {
            value = call.called_expression();
            continue;
        }
        let is_name = matches!(
            value.kind(),
            SyntaxKind::ArrayExpr
                | SyntaxKind::DeclReferenceExpr
                | SyntaxKind::GenericSpecializationExpr
                | SyntaxKind::MemberAccessExpr
        );
        if is_name && file.text(*value) == type_name {
            return true;
        }
        let inner = match value.as_::<GenericSpecializationExprSyntax<'_>>() {
            Some(generic) => Some(generic.expression()),
            None => value
                .as_::<MemberAccessExprSyntax<'_>>()
                .and_then(|access| access.base()),
        };
        let Some(inner) = inner else {
            return false;
        };
        value = inner;
    }
}

fn default_literal_type(value: ExprSyntax<'_>) -> Option<&'static str> {
    match value.kind() {
        SyntaxKind::BooleanLiteralExpr => Some("Bool"),
        SyntaxKind::FloatLiteralExpr => Some("Double"),
        SyntaxKind::IntegerLiteralExpr => Some("Int"),
        SyntaxKind::StringLiteralExpr => Some("String"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn compares_the_accessed_type() {
        assert_marked(
            "redundant_type_annotation",
            "",
            "let a↓: [A] = [A]()\nlet a: A = A?.b\nlet a: B = A.B()\nlet a↓: A = A.b!",
        );
    }

    #[test]
    fn keeps_comments_in_place() {
        assert_eq!(
            fixed("redundant_type_annotation", "let a: /* why */ A = A()"),
            "let a: /* why */ A = A()"
        );
    }

    #[test]
    fn keeps_a_type_that_the_value_alone_may_not_give() {
        for source in ["let s: Shape = Shape.unit", "let x: Cfg = Cfg.load()"] {
            assert_eq!(fixed("redundant_type_annotation", source), source);
        }
        assert_eq!(
            fixed("redundant_type_annotation", "let u: URL = URL(string: a)!"),
            "let u = URL(string: a)!"
        );
    }
}

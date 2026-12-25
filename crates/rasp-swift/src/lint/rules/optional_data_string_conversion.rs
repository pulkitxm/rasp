use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, InitializerClauseSyntax,
    LabeledExprSyntax, MemberAccessExprSyntax, PatternBindingSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("optional_data_string_conversion", check);

const REASON: &str =
    "Prefer failable `String(bytes:encoding:)` initializer when converting `Data` to `String`";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let includes_implicit_init =
        options.bool("include_implicit_init", false) || options.bool("allow_implicit_init", false);
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if decodes_utf8(call) && creates_string(call, includes_implicit_init) {
            report.at(call.start_position(), REASON);
        }
    }
}

fn decodes_utf8(call: FunctionCallExprSyntax<'_>) -> bool {
    let mut arguments = call.arguments().iter();
    let (Some(data), Some(encoding), None) = (arguments.next(), arguments.next(), arguments.next())
    else {
        return false;
    };
    has_label(data, "decoding")
        && has_label(encoding, "as")
        && is_utf8_metatype(encoding.expression())
}

fn has_label(argument: LabeledExprSyntax<'_>, name: &str) -> bool {
    argument.label().is_some_and(|label| label.text() == name)
}

fn is_utf8_metatype(expression: ExprSyntax<'_>) -> bool {
    let Some(member) = expression.as_::<MemberAccessExprSyntax<'_>>() else {
        return false;
    };
    member.decl_name().description() == "self"
        && member
            .base()
            .is_some_and(|base| base.description() == "UTF8")
}

fn creates_string(call: FunctionCallExprSyntax<'_>, includes_implicit_init: bool) -> bool {
    let called = call.called_expression();
    let Some(member) = called.as_::<MemberAccessExprSyntax<'_>>() else {
        return is_string(called);
    };
    member.decl_name().base_name().text() == "init"
        && member.base().map_or_else(
            || includes_implicit_init || is_value_of_string(call),
            is_string,
        )
}

fn is_string(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<DeclReferenceExprSyntax<'_>>()
        .is_some_and(|name| name.base_name().text() == "String")
}

fn is_value_of_string(call: FunctionCallExprSyntax<'_>) -> bool {
    call.parent()
        .and_then(|parent| parent.as_::<InitializerClauseSyntax<'_>>())
        .and_then(|initializer| initializer.parent()?.as_::<PatternBindingSyntax<'_>>())
        .and_then(PatternBindingSyntax::type_annotation)
        .is_some_and(|annotation| annotation.type_().description().trim() == "String")
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "optional_data_string_conversion";

    #[test]
    fn the_type_of_the_binding_names_the_initializer() {
        assert_marked(
            RULE,
            "",
            "let a: String = ↓.init(decoding: b, as: UTF8.self)",
        );
        assert_marked(
            RULE,
            "",
            "let a: String? = .init(decoding: b, as: UTF8.self)",
        );
        assert_marked(
            RULE,
            "",
            "let a: String = try .init(decoding: b, as: UTF8.self)",
        );
    }

    #[test]
    fn both_names_of_the_option_include_every_initializer() {
        let marked = "a(↓.init(decoding: b, as: UTF8.self))";
        assert_marked(RULE, "{include_implicit_init: true}", marked);
        assert_marked(RULE, "{allow_implicit_init: true}", marked);
    }

    #[test]
    fn nested_conversions_are_found() {
        let marked = "↓String(decoding: ↓String.init(decoding: b, as: UTF8.self), as: UTF8.self)";
        assert_marked(RULE, "", marked);
        assert_marked(RULE, "", "Swift.String(decoding: b, as: UTF8.self)");
    }
}

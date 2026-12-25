use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, MemberAccessExprSyntax,
    SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("legacy_swiftui_aspect_ratio", check);

const REASON: &str = "Prefer `scaledToFit()` or `scaledToFill()` over `aspectRatio(contentMode:)` with a constant content mode";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if !has_constant_mode(call) {
            continue;
        }
        if let Some(name) = called_name(call.called_expression()) {
            report.at(name.base_name().start_position(), REASON);
        }
    }
}

fn called_name(called: ExprSyntax<'_>) -> Option<DeclReferenceExprSyntax<'_>> {
    let name = match called.as_::<MemberAccessExprSyntax<'_>>() {
        Some(access) => access.decl_name(),
        None => called.as_()?,
    };
    (name.base_name().text() == "aspectRatio").then_some(name)
}

fn has_constant_mode(call: FunctionCallExprSyntax<'_>) -> bool {
    let Some(argument) = call.arguments().only() else {
        return false;
    };
    if argument
        .label()
        .is_none_or(|label| label.text() != "contentMode")
    {
        return false;
    }
    let Some(mode) = argument.expression().as_::<MemberAccessExprSyntax<'_>>() else {
        return false;
    };
    let has_known_type = mode.base().is_none_or(|base| {
        base.as_::<DeclReferenceExprSyntax<'_>>()
            .is_some_and(|type_| type_.base_name().text() == "ContentMode")
    });
    has_known_type && matches!(mode.decl_name().base_name().text(), "fit" | "fill")
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_what_only_types_could_rewrite_safely() {
        for source in [
            "x.aspectRatio(contentMode: .fit)",
            "a.b { x.aspectRatio(contentMode: ContentMode.fill) }",
        ] {
            assert_eq!(fixed("legacy_swiftui_aspect_ratio", source), source);
        }
    }
}

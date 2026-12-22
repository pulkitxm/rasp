use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, MemberAccessExprSyntax,
    PostfixIfConfigExprSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("legacy_swiftui_aspect_ratio", check);

const REASON: &str = "Prefer `scaledToFit()` or `scaledToFill()` over `aspectRatio(contentMode:)` with a constant content mode";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let Some(replacement) = replacement(call) else {
            continue;
        };
        let Some((name, base)) = called_name(call.called_expression()) else {
            continue;
        };
        let position = name.base_name().start_position();
        report.at(position, REASON);
        let Some(paren) = call.right_paren() else {
            continue;
        };
        let end = paren.end_position_before_trailing_trivia();
        let (start, period) = match base.filter(|base| is_joinable(*base, name)) {
            Some(base) => (base.end_position_before_trailing_trivia(), "."),
            None => (position, ""),
        };
        if file.comments_between(start, end).is_empty() {
            report.edit(position, start..end, format!("{period}{replacement}()"));
        }
    }
}

fn called_name(
    called: ExprSyntax<'_>,
) -> Option<(DeclReferenceExprSyntax<'_>, Option<ExprSyntax<'_>>)> {
    let (name, base) = match called.as_::<MemberAccessExprSyntax<'_>>() {
        Some(access) => (access.decl_name(), access.base()),
        None => (called.as_()?, None),
    };
    (name.base_name().text() == "aspectRatio").then_some((name, base))
}

fn is_joinable(base: ExprSyntax<'_>, name: DeclReferenceExprSyntax<'_>) -> bool {
    name.module_selector().is_none() && !base.is::<PostfixIfConfigExprSyntax<'_>>()
}

fn replacement(call: FunctionCallExprSyntax<'_>) -> Option<&'static str> {
    let argument = call.arguments().only()?;
    if argument.label()?.text() != "contentMode" {
        return None;
    }
    let mode = argument.expression().as_::<MemberAccessExprSyntax<'_>>()?;
    let has_known_type = mode.base().is_none_or(|base| {
        base.as_::<DeclReferenceExprSyntax<'_>>()
            .is_some_and(|type_| type_.base_name().text() == "ContentMode")
    });
    match mode.decl_name().base_name().text() {
        "fit" if has_known_type => Some("scaledToFit"),
        "fill" if has_known_type => Some("scaledToFill"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    const RULE: &str = "legacy_swiftui_aspect_ratio";

    #[test]
    fn fixes_nested_calls() {
        let source = "a.b { x.aspectRatio(contentMode: .fit) }\n    .aspectRatio(contentMode: ContentMode.fill) {}\n";
        assert_eq!(
            fixed(RULE, source),
            "a.b { x.scaledToFit() }.scaledToFill() {}\n"
        );
    }

    #[test]
    fn fix_keeps_the_period_and_comments() {
        assert_eq!(
            fixed(RULE, "x = .aspectRatio(contentMode: .fit)\n"),
            "x = .scaledToFit()\n"
        );
        let source = "a\n#if X\n.b()\n#endif\n.aspectRatio(contentMode: .fit)\n";
        assert!(fixed(RULE, source).ends_with("#endif\n.scaledToFit()\n"));
        let source = "a // why\n    .aspectRatio(contentMode: .fit)\n";
        assert_eq!(fixed(RULE, source), source);
    }
}

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::views::{hides_content, is_in_view, is_member, is_named, labelled, modifier_name};
use crate::syntax::{
    ArrayExprSyntax, ExprSyntax, FunctionCallExprSyntax, LabeledExprSyntax, MemberAccessExprSyntax,
    Syntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("accessibility_trait_for_button", check).opt_in();

const REASON: &str = "All views with tap gestures added should include the .isButton or the \
                      .isLink accessibility traits";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if adds_tap(call)
            && is_in_view(*call)
            && !chain(call.called_expression()).any(is_accessible)
            && !call
                .ancestors()
                .filter_map(Syntax::as_)
                .any(|parent| is_accessible(parent) || is_control(parent))
        {
            report.at(call.start_position(), REASON);
        }
    }
}

fn adds_tap(call: FunctionCallExprSyntax<'_>) -> bool {
    match modifier_name(call) {
        Some("onTapGesture") => counts_one_tap(call),
        Some("gesture" | "highPriorityGesture" | "simultaneousGesture") => call
            .arguments()
            .first()
            .and_then(|argument| chain(argument.expression()).last())
            .is_some_and(|gesture| {
                is_named(gesture.called_expression(), "TapGesture") && counts_one_tap(gesture)
            }),
        _ => false,
    }
}

fn counts_one_tap(call: FunctionCallExprSyntax<'_>) -> bool {
    labelled(call, "count").is_none_or(|count| count.tokens().map(|token| token.text()).eq(["1"]))
}

fn chain<'a>(expression: ExprSyntax<'a>) -> impl Iterator<Item = FunctionCallExprSyntax<'a>> {
    std::iter::successors(Some(expression), |expression| {
        if let Some(call) = expression.as_::<FunctionCallExprSyntax<'a>>() {
            return Some(call.called_expression());
        }
        expression.as_::<MemberAccessExprSyntax<'a>>()?.base()
    })
    .filter_map(|expression| expression.as_())
}

fn is_accessible(call: FunctionCallExprSyntax<'_>) -> bool {
    let traits = match modifier_name(call) {
        Some("accessibilityAddTraits") => {
            let first = call.arguments().first();
            first.map(LabeledExprSyntax::expression)
        }
        Some("accessibility") => labelled(call, "addTraits"),
        _ => None,
    };
    traits.is_some_and(contains_button_or_link) || hides_content(call)
}

fn contains_button_or_link(traits: ExprSyntax<'_>) -> bool {
    if let Some(list) = traits.as_::<ArrayExprSyntax<'_>>() {
        let mut elements = list.elements().iter();
        return elements.any(|element| contains_button_or_link(element.expression()));
    }
    is_member(traits, &["isButton", "isLink"])
}

fn is_control(call: FunctionCallExprSyntax<'_>) -> bool {
    let called = call.called_expression();
    is_named(called, "Button") || is_named(called, "Link")
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn looks_along_the_chain() {
        assert_marked(
            "accessibility_trait_for_button",
            "",
            "struct V: View {\n  var body: some View {\n    ↓a.onTapGesture { }.accessibilityAddTraits([.isHeader])\n  }\n}",
        );
        assert_marked(
            "accessibility_trait_for_button",
            "",
            "struct V: View {\n  var body: some View {\n    a.accessibilityAddTraits([.isHeader, .isLink]).onTapGesture { }\n  }\n}",
        );
    }

    #[test]
    fn counts_the_taps() {
        assert_marked(
            "accessibility_trait_for_button",
            "",
            "struct V: View {\n  var body: some View {\n    a.gesture(TapGesture(count: 2).onEnded { })\n  }\n}",
        );
        assert_marked(
            "accessibility_trait_for_button",
            "",
            "struct V: View {\n  var body: some View {\n    ↓a.gesture(TapGesture(count: 1).onEnded { })\n  }\n}",
        );
    }
}

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::views::{hides_content, is_in_view, is_member, is_named, labelled, modifier_name};
use crate::syntax::{
    FunctionCallExprSyntax, LabeledExprSyntax, MemberAccessExprSyntax,
    MultipleTrailingClosureElementSyntax, Syntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("accessibility_label_for_image", check).opt_in();

const REASON: &str = "Images that provide context should have an accessibility label or should be \
                      explicitly hidden from accessibility";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if is_image(call)
            && is_in_view(*call)
            && !call
                .ancestors()
                .filter_map(Syntax::as_)
                .any(describes_content)
            && !call.ancestors().any(is_icon_of_label)
        {
            report.at(call.start_position(), REASON);
        }
    }
}

fn is_image(call: FunctionCallExprSyntax<'_>) -> bool {
    let called = call.called_expression();
    let is_from_module = is_member(called, &["Image"])
        && called
            .as_::<MemberAccessExprSyntax<'_>>()
            .and_then(MemberAccessExprSyntax::base)
            .is_some_and(|base| is_named(base, "SwiftUI"));
    (is_from_module || is_named(called, "Image"))
        && ["decorative", "label"]
            .iter()
            .all(|label| labelled(call, label).is_none())
}

fn describes_content(call: FunctionCallExprSyntax<'_>) -> bool {
    let is_described = match modifier_name(call) {
        Some("accessibilityLabel" | "accessibilityValue" | "accessibilityHint") => true,
        Some("accessibilityElement") => {
            call.arguments().is_empty()
                || labelled(call, "children").is_some_and(|value| is_member(value, &["ignore"]))
        }
        Some("accessibility") => ["hint", "label", "value"]
            .iter()
            .any(|label| labelled(call, label).is_some()),
        _ => is_named(call.called_expression(), "NavigationLink"),
    };
    is_described || hides_content(call)
}

fn is_icon_of_label(node: Syntax<'_>) -> bool {
    let label = match node.as_::<LabeledExprSyntax<'_>>() {
        Some(argument) => argument.label(),
        None => node
            .as_::<MultipleTrailingClosureElementSyntax<'_>>()
            .map(|closure| closure.label()),
    };
    label.is_some_and(|label| label.text() == "icon")
        && node
            .parent()
            .and_then(Syntax::parent)
            .and_then(Syntax::as_::<FunctionCallExprSyntax<'_>>)
            .is_some_and(|call| is_named(call.called_expression(), "Label"))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn follows_the_modifiers_of_containers() {
        assert_marked(
            "accessibility_label_for_image",
            "",
            "struct V: View {\n  var body: some View {\n    HStack { ForEach(a) { b in return Image(b) } }.accessibilityHidden(true)\n  }\n}",
        );
        assert_marked(
            "accessibility_label_for_image",
            "",
            "struct V: View {\n  var body: some View {\n    HStack { ↓Image(b) }.accessibilityHidden(c)\n  }\n}",
        );
    }

    #[test]
    fn checks_views_with_nested_types() {
        assert_marked(
            "accessibility_label_for_image",
            "",
            r#"struct V: View {
  struct W { }
  let a = ↓Image("a")
}
struct W { let a = Image("a") }"#,
        );
    }

    #[test]
    fn knows_the_icon_of_a_label() {
        assert_marked(
            "accessibility_label_for_image",
            "",
            "struct V: View {\n  var body: some View {\n    Label { Text(a) } icon: { Image(b) }\n  }\n}",
        );
        assert_marked(
            "accessibility_label_for_image",
            "",
            "struct V: View {\n  var body: some View {\n    Label { ↓Image(b) } icon: { }\n  }\n}",
        );
    }
}

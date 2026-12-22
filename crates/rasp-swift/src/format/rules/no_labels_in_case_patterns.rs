use super::FormatRule;
use crate::format::context::Context;
use crate::format::convenience::{with_children, with_layout};
use crate::syntax::{
    ExpressionPatternSyntax, FunctionCallExprSyntax, LabeledExprSyntax, PatternExprSyntax,
    SwitchCaseItemSyntax, SwitchCaseLabelSyntax, Syntax, SyntaxCollection, SyntaxRewriter,
    ValueBindingPatternSyntax,
};

pub struct NoLabelsInCasePatterns<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for NoLabelsInCasePatterns<'a> {
    const NAME: &'static str = "NoLabelsInCasePatterns";

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(label) = node.as_::<SwitchCaseLabelSyntax<'a>>() else {
            return self.visit_children(node);
        };
        let case_items = label.case_items();
        let new_case_items: Vec<_> = case_items
            .iter()
            .map(|item| Some(case_item_without_redundant_labels(item).raw()))
            .collect();
        with_children(
            node,
            &[(
                SwitchCaseLabelSyntax::CASE_ITEMS,
                Some(with_layout(*case_items, &new_case_items)),
            )],
        )
    }
}

fn case_item_without_redundant_labels(item: SwitchCaseItemSyntax<'_>) -> Syntax<'_> {
    let Some(expression_pattern) = item.pattern().as_::<ExpressionPatternSyntax<'_>>() else {
        return *item;
    };
    let Some(call) = expression_pattern
        .expression()
        .as_::<FunctionCallExprSyntax<'_>>()
    else {
        return *item;
    };
    let arguments = call.arguments();
    let new_arguments: Vec<_> = arguments
        .iter()
        .map(|argument| Some(argument_without_redundant_label(argument).raw()))
        .collect();
    let new_call = with_children(
        *call,
        &[(
            FunctionCallExprSyntax::ARGUMENTS,
            Some(with_layout(*arguments, &new_arguments)),
        )],
    );
    let new_pattern = with_children(
        *expression_pattern,
        &[(ExpressionPatternSyntax::EXPRESSION, Some(new_call))],
    );
    with_children(*item, &[(SwitchCaseItemSyntax::PATTERN, Some(new_pattern))])
}

fn argument_without_redundant_label(argument: LabeledExprSyntax<'_>) -> Syntax<'_> {
    if !has_redundant_label(argument) {
        return *argument;
    }
    with_children(
        *argument,
        &[
            (LabeledExprSyntax::LABEL, None),
            (LabeledExprSyntax::COLON, None),
        ],
    )
}

fn has_redundant_label(argument: LabeledExprSyntax<'_>) -> bool {
    let value_binding = argument
        .expression()
        .as_::<PatternExprSyntax<'_>>()
        .and_then(|expr| expr.pattern().as_::<ValueBindingPatternSyntax<'_>>());
    let (Some(label), Some(value_binding)) = (argument.label(), value_binding) else {
        return false;
    };
    value_binding.pattern().trimmed_description() == label.text()
}

#[cfg(test)]
mod tests {
    use super::NoLabelsInCasePatterns;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn redundant_case_labels() {
        assert_formatting(
            NoLabelsInCasePatterns::NAME,
            r#"
        switch treeNode {
        case .root(let data):
          break
        case .subtree(left: let /*hello*/left, right: let right):
          break
        case .leaf(element: let element):
          break
        }
        "#,
            r#"
        switch treeNode {
        case .root(let data):
          break
        case .subtree(let /*hello*/left, let right):
          break
        case .leaf(let element):
          break
        }
        "#,
        );
    }
}

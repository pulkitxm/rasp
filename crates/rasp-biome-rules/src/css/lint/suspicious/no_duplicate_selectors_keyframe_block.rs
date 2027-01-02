use std::collections::HashSet;

use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_css_syntax::{AnyCssKeyframesItem, AnyCssKeyframesSelector, CssKeyframesBlock};
use biome_diagnostics::Severity;
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::no_duplicate_selectors_keyframe_block::NoDuplicateSelectorsKeyframeBlockOptions;

declare_lint_rule! {
    /// Disallow duplicate selectors within keyframe blocks.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// @keyframes foo { from {} from {} }
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// @keyframes foo { from {} FROM {} }
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// @keyframes foo { 0% {} 0% {} }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// @keyframes foo { 0% {} 100% {} }
    /// ```
    ///
    /// ```css
    /// @keyframes foo { from {} to {} }
    /// ```
    ///
    pub NoDuplicateSelectorsKeyframeBlock {
        version: "1.8.0",
        name: "noDuplicateSelectorsKeyframeBlock",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources:&[RuleSource::Stylelint("keyframe-block-no-duplicate-selectors").same(), RuleSource::EslintCss("no-duplicate-keyframe-selectors").same()],
    }
}

impl Rule for NoDuplicateSelectorsKeyframeBlock {
    type Query = Ast<CssKeyframesBlock>;
    type State = TextRange;
    type Signals = Vec<Self::State>;
    type Options = NoDuplicateSelectorsKeyframeBlockOptions;

    fn run(ctx: &RuleContext<Self>) -> Vec<Self::State> {
        let mut seen: HashSet<Vec<String>> = HashSet::new();
        let mut found = Vec::new();
        for item in ctx.query().items() {
            let AnyCssKeyframesItem::CssKeyframesItem(item) = item else {
                continue;
            };
            let selectors: Vec<_> = item
                .selectors()
                .into_iter()
                .filter_map(Result::ok)
                .collect();
            let Some(first) = selectors.first() else {
                continue;
            };
            let mut names: Vec<String> = selectors.iter().map(place_in_time).collect();
            names.sort_unstable();
            if !seen.insert(names) {
                found.push(first.range());
            }
        }
        found
    }

    fn diagnostic(_: &RuleContext<Self>, range: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                range,
                markup! {
                   "The duplicate keyframe selector is overwritten by later one."
                },
            )
            .note(markup! {
                    "Consider using a different percentage value or keyword to avoid duplication"
            }),
        )
    }
}

fn place_in_time(selector: &AnyCssKeyframesSelector) -> String {
    let text = selector.to_trimmed_text().text().to_ascii_lowercase();
    match text.as_str() {
        "from" => "0%".to_owned(),
        "to" => "100%".to_owned(),
        _ => text,
    }
}

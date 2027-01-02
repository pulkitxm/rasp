use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_css_syntax::{
    AnyCssPseudoClassNth, CssPseudoClassFunctionSelectorList, CssPseudoClassNthSelector,
};
use biome_diagnostics::Severity;
use biome_rowan::{AstNode, SyntaxNodeCast};
use biome_rule_options::no_unmatchable_anb_selector::NoUnmatchableAnbSelectorOptions;

declare_lint_rule! {
    /// Disallow `An+B` formulas that cannot select an element.
    ///
    /// Pseudo-classes such as `:nth-child()` use an `An+B` formula to describe element positions:
    /// `A` controls the interval and `B` is the starting offset. Element positions begin at `1`, so
    /// a formula that produces only `0` can never match.
    ///
    /// See the [CSS syntax specification](https://www.w3.org/TR/css-syntax-3/#anb-microsyntax)
    /// for the complete formula syntax.
    ///
    /// ## SCSS limitations
    ///
    /// An+B expressions containing SCSS interpolation are ignored because their evaluated value is
    /// unknown.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// a:nth-child(0) {}
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// a:nth-last-child(0n) {}
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// a:nth-of-type(0n+0) {}
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// a:nth-last-of-type(0 of a) {}
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// a:nth-child(1) {}
    /// ```
    ///
    /// ```css
    /// a:nth-last-child(1n) {}
    /// ```
    ///
    /// ```css
    /// a:nth-of-type(1n+0) {}
    /// ```
    ///
    /// ```css
    /// a:nth-last-of-type(1 of a) {}
    /// ```
    ///
    pub NoUnmatchableAnbSelector {
        version: "1.8.0",
        name: "noUnmatchableAnbSelector",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("selector-anb-no-unmatchable").same(), RuleSource::EslintCss("no-unmatchable-selectors").inspired()],
    }
}

impl Rule for NoUnmatchableAnbSelector {
    type Query = Ast<CssPseudoClassNthSelector>;
    type State = CssPseudoClassNthSelector;
    type Signals = Option<Self::State>;
    type Options = NoUnmatchableAnbSelectorOptions;

    fn run(ctx: &RuleContext<Self>) -> Option<Self::State> {
        let node = ctx.query();
        let nth = node.nth().ok()?;
        if is_unmatchable(&nth) && !is_within_not_pseudo_class(&nth) {
            return Some(node.clone());
        }
        None
    }

    fn diagnostic(_: &RuleContext<Self>, node: &Self::State) -> Option<RuleDiagnostic> {
        let span = node.range();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                span,
                markup! {
                    "This selector will never match any elements."
                },
            )
            .note(markup! {
                    "Avoid using An+B selectors that always evaluate to 0."
            }).note(markup! {
                "For more details, see "<Hyperlink href="https://www.w3.org/TR/css-syntax-3/#anb-microsyntax">"the official spec for An+B selectors"</Hyperlink>"."
            })
        )
    }
}

fn is_unmatchable(nth: &AnyCssPseudoClassNth) -> bool {
    let text = nth.to_trimmed_text().text().to_ascii_lowercase();
    let text: String = text.split_whitespace().collect();
    let Some((step, start)) = text.split_once('n') else {
        return text.parse::<i64>().is_ok_and(|place| place <= 0);
    };
    let step = match step {
        "" | "+" => Ok(1),
        "-" => Ok(-1),
        _ => step.parse::<i64>(),
    };
    let start = if start.is_empty() {
        Ok(0)
    } else {
        start.parse::<i64>()
    };
    matches!((step, start), (Ok(..=0), Ok(..=0)))
}

// Check if the nth selector is effective within a `not` pseudo class
// Example: a:not(:nth-child(0)) returns true
//          a:not(:not(:nth-child(0))) returns false
fn is_within_not_pseudo_class(node: &AnyCssPseudoClassNth) -> bool {
    let number_of_not = node
        .syntax()
        .ancestors()
        .skip(1)
        .filter_map(|n| n.cast::<CssPseudoClassFunctionSelectorList>())
        .filter_map(|n| n.name().ok())
        .filter_map(|n| n.value_token().ok())
        .filter(|n| n.text_trimmed() == "not")
        .count();
    number_of_not % 2 == 1
}

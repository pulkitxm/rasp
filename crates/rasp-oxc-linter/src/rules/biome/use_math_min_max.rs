use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseMathMinMax(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Prefer `Math.min()` and `Math.max()` over ternaries for simple comparisons.
    ///
    /// ### Why is this bad?
    ///
    /// Replacing ternary comparisons like `a > b ? b : a` with `Math.min(a, b)` makes the intent clearer and keeps equivalent min/max comparisons consistent across a codebase.
    ///
    /// This rule only targets straightforward min/max ternaries and ignores operands that are obviously not numeric, such as `bigint` and `Date` values.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// height > 50 ? 50 : height;
    /// ```
    ///
    /// ```js
    /// height < 50 ? 50 : height;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// Math.min(height, 50);
    /// ```
    ///
    /// ```js
    /// Math.max(height, 50);
    /// ```
    ///
    /// ```js
    /// foo ? foo : bar;
    /// ```
    UseMathMinMax,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description =
        "Prefer `Math.min()` and `Math.max()` over ternaries for simple comparisons.",
);

impl Rule for UseMathMinMax {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useMathMinMax", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useMathMinMax", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

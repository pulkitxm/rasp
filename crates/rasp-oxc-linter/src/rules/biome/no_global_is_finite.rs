use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoGlobalIsFinite(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Use `Number.isFinite` instead of global `isFinite`.
    ///
    /// ### Why is this bad?
    ///
    /// `Number.isFinite()` and `isFinite()` [do not have the same behavior](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Number/isFinite#difference_between_number.isfinite_and_global_isfinite).
    /// When the argument to `isFinite()` is not a number, the value is first coerced to a number.
    /// `Number.isFinite()` does not perform this coercion.
    /// Therefore, it is a more reliable way to test whether a number is finite.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// isFinite(false); // true
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// Number.isFinite(false); // false
    /// ```
    NoGlobalIsFinite,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Use `Number.isFinite` instead of global `isFinite`.",
);

impl Rule for NoGlobalIsFinite {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noGlobalIsFinite", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noGlobalIsFinite", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

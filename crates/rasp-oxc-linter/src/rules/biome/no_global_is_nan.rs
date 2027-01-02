use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoGlobalIsNan(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Use `Number.isNaN` instead of global `isNaN`.
    ///
    /// ### Why is this bad?
    ///
    /// `Number.isNaN()` and `isNaN()` [do not have the same behavior](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/isNaN#description).
    /// When the argument to `isNaN()` is not a number, the value is first coerced to a number.
    /// `Number.isNaN()` does not perform this coercion.
    /// Therefore, it is a more reliable way to test whether a value is `NaN`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// isNaN({}); // true
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// Number.isNaN({}); // false
    /// ```
    NoGlobalIsNan,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Use `Number.isNaN` instead of global `isNaN`.",
);

impl Rule for NoGlobalIsNan {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noGlobalIsNan", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noGlobalIsNan", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

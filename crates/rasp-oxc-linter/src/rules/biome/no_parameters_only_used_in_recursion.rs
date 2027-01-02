use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoParametersOnlyUsedInRecursion(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow function parameters that are only used in recursive calls.
    ///
    /// ### Why is this bad?
    ///
    /// A parameter that is only passed to recursive calls is effectively unused
    /// and can be removed or replaced with a constant, simplifying the function.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// function factorial(n, acc) {
    ///     if (n === 0) return 1;
    ///     return factorial(n - 1, acc);
    /// }
    /// ```
    ///
    /// ```js
    /// function countdown(n, step) {
    ///     if (n === 0) return 0;
    ///     return countdown(n - step, step);
    /// }
    /// ```
    ///
    /// ```js
    /// class Counter {
    ///     count(n, acc) {
    ///         if (n === 0) return 0;
    ///         return this.count(n - 1, acc);
    ///     }
    /// }
    /// ```
    ///
    /// ```js
    /// function fn(n, acc) {
    ///     if (n === 0) return 0;
    ///     return fn(n - 1, acc || 0);
    /// }
    /// ```
    ///
    /// ```js
    /// class Counter {
    ///     count(n, acc) {
    ///         if (n === 0) return 0;
    ///         return this?.count(n - 1, acc);
    ///     }
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// function factorial(n, acc) {
    ///     if (n === 0) return acc;
    ///     return factorial(n - 1, acc * n);
    /// }
    /// ```
    ///
    /// ```js
    /// function countdown(n, step) {
    ///     console.log(step);
    ///     if (n === 0) return 0;
    ///     return countdown(n - step, step);
    /// }
    /// ```
    ///
    /// ```js
    /// function fn(n, threshold) {
    ///     if (n > threshold) return n;
    ///     return fn(n + 1, threshold);
    /// }
    /// ```
    NoParametersOnlyUsedInRecursion,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Disallow function parameters that are only used in recursive calls.",
);

impl Rule for NoParametersOnlyUsedInRecursion {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noParametersOnlyUsedInRecursion", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noParametersOnlyUsedInRecursion", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUselessElse(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow `else` block when the `if` block breaks early.
    ///
    /// ### Why is this bad?
    ///
    /// If an `if` block breaks early using a breaking statement (`return`, `break`, `continue`, or `throw`),
    /// then the `else` block becomes useless.
    /// Its contents can be placed outside of the block.
    ///
    /// If an `if` block breaks early using a breaking statement (`return`, `break`, `continue`, or `throw`),
    /// then the `else` block becomes unnecessary.
    /// This is because the content of the `else` block will never be executed in conjunction with the `if` block,
    /// as the breaking statement ensures the control flow exits the `if` block immediately.
    /// Therefore, the `else` block is redundant, and its content can be placed outside of the block,
    /// reducing the indentation level by one.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// while (x > 0) {
    ///     if (f(x)) {
    ///         break;
    ///     } else {
    ///         x++
    ///     }
    /// }
    /// ```
    ///
    /// ```js
    /// function f(x) {
    ///     if (x < 0) {
    ///         return 0;
    ///     } else {
    ///         return x;
    ///     }
    /// }
    /// ```
    ///
    /// ```js
    /// function f(x) {
    ///     if (x < 0) {
    ///         throw new RangeError();
    ///     } else {
    ///         return x;
    ///     }
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// function f(x) {
    ///     if (x < 0) {
    ///         return 0;
    ///     }
    ///     return x;
    /// }
    /// ```
    ///
    /// ```js
    /// function f(x) {
    ///     if (x < 0) {
    ///         console.info("negative number");
    ///     } else if (x > 0) {
    ///         return x;
    ///     } else {
    ///         console.info("number 0");
    ///     }
    /// }
    /// ```
    NoUselessElse,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow `else` block when the `if` block breaks early.",
);

impl Rule for NoUselessElse {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUselessElse", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUselessElse", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

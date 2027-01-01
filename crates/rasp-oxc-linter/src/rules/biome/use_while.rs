use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseWhile(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce the use of `while` loops instead of `for` loops when the initializer and update expressions are not needed.
    ///
    /// ### Why is this bad?
    ///
    /// A `for` loop without a condition, such as `for (;;)`, is reported as well,
    /// and the fix replaces it with `while (true)`.
    ///
    /// The fix removes comments placed inside the initializer and update parts
    /// of the loop header. For example, `for (/* a */; x; /* b */)` becomes
    /// `while (x)`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// for (; x.running;) {
    ///     x.step();
    /// }
    /// ```
    ///
    /// ```js
    /// for (;;) {
    ///     x.step();
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// for (let x = 0; x < 10; i++) {}
    /// ```
    ///
    /// ```js
    /// let x = 0
    /// for (; x < 10; i++) {}
    /// ```
    ///
    /// ```js
    /// for (let x = 0; x < 10;) {
    ///     i++
    /// }
    /// ```
    UseWhile,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Enforce the use of `while` loops instead of `for` loops when the initializer and update expressions are not needed.",
);

impl Rule for UseWhile {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useWhile", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useWhile", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

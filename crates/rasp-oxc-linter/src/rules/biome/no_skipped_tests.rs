use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoSkippedTests(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow disabled tests.
    ///
    /// ### Why is this bad?
    ///
    /// Disabled tests are useful when developing and debugging, although they should not be committed in production.
    ///
    /// The rule detects the following patterns:
    /// - `describe.skip`, `it.skip`, `test.skip`
    /// - `describe.fixme`, `it.fixme`, `test.fixme`
    /// - `test.describe.skip`, `test.describe.fixme`
    /// - `test.describe.parallel.skip`, `test.describe.serial.skip`
    /// - `test.describe.parallel.fixme`, `test.describe.serial.fixme`
    /// - `test.step.skip`, `test.step.fixme`
    /// - `xdescribe`, `xit`, `xtest`
    /// - Bracket notation: `test["skip"]`, `test["fixme"]`
    /// - Bare `test.skip()` / `test.fixme()` calls (0 arguments)
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// describe.skip("test", () => {});
    /// ```
    ///
    /// ```js
    /// test.skip("test", () => {});
    /// ```
    ///
    /// ```js
    /// test.fixme("needs fixing", async () => {});
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// test.only("test", () => {});
    /// test("test", () => {});
    /// ```
    NoSkippedTests,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Disallow disabled tests.",
);

impl Rule for NoSkippedTests {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noSkippedTests", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noSkippedTests", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoFocusedTests(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow focused tests.
    ///
    /// ### Why is this bad?
    ///
    /// Disabled test are useful when developing and debugging, because it forces the test suite to run only certain tests.
    ///
    /// However, in pull/merge request, you usually want to run all the test suite.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// describe.only("foo", () => {});
    /// ```
    ///
    /// ```js
    /// test.only("foo", () => {});
    /// ```
    ///
    /// ```js
    /// test.only.each([["a"]])("%s", (a) => {});
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    /// ```js
    /// test("foo", () => {});
    /// ```
    ///
    /// ```js
    /// test.each([["a"]])("%s", (a) => {});
    /// ```
    NoFocusedTests,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Disallow focused tests.",
);

impl Rule for NoFocusedTests {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noFocusedTests", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noFocusedTests", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

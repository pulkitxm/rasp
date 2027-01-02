use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseValidTestTitle(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct UseValidTestTitleConfig {
    /// Words that no title may hold.
    disallowed_words: Option<Vec<String>>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce valid titles for unit test cases and test suites.
    ///
    /// ### Why is this bad?
    ///
    /// Checks that the titles of test blocks (`describe`, `test`, `it`) are valid:
    /// - Titles must not be empty.
    /// - Titles must not have accidental leading or trailing whitespace.
    /// - Titles must be string or template literals.
    /// - Titles must not contain disallowed words (if configured).
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// it("", () => {});
    /// ```
    ///
    /// ```js
    /// describe(" foo", () => {});
    /// ```
    ///
    /// ```js
    /// test(123, () => {});
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// it("should work", () => {});
    /// describe("my suite", () => {});
    /// ```
    ///
    /// ### Options
    ///
    /// ### `disallowedWords`
    ///
    /// A list of words that are not allowed in test titles. Matching is whole-word and case-insensitive.
    ///
    /// Default: `[]`
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "disallowedWords": ["skip", "only"]
    ///     }
    /// }
    /// ```
    UseValidTestTitle,
    biome,
    nursery,
    fix,
    config = UseValidTestTitleConfig,
    version = "0.2.0",
    short_description = "Enforce valid titles for unit test cases and test suites.",
);

impl Rule for UseValidTestTitle {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useValidTestTitle", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useValidTestTitle", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

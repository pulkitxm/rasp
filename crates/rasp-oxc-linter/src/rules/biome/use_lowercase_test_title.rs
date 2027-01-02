use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseLowercaseTestTitle(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct UseLowercaseTestTitleConfig {
    /// Words that a title may begin with in upper case.
    allowed_prefixes: Option<Vec<String>>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Require test and test suite titles to start with a lowercase letter.
    ///
    /// ### Why is this bad?
    ///
    /// Titles of `describe`, `test`, `it`, and `bench` blocks often read as a sentence,
    /// such as `it("returns the cached value")`.
    /// Starting every title with a lowercase letter keeps test reports consistent.
    ///
    /// Only the first character of the title is checked, so names and acronyms later in the title can keep their capitalization.
    /// Titles built from a template literal with `${}` placeholders are not checked.
    ///
    /// The fix is unsafe because test runners use titles to name stored snapshots and to select which tests to run.
    /// Renaming a test can leave its stored snapshot orphaned.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// it("Returns the cached value", () => {});
    /// ```
    ///
    /// ```js
    /// describe(`Cache`, () => {});
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// it("returns the cached value", () => {});
    /// describe("cache", () => {});
    /// test("parses JSON input", () => {});
    /// test("123 is a number", () => {});
    /// ```
    ///
    /// ### Options
    ///
    /// ### `allowedPrefixes`
    ///
    /// Type: `string[]`
    ///
    /// Default: `[]`
    ///
    /// A list of prefixes. Titles that start with one of these prefixes are not checked.
    /// Uppercase and lowercase letters are treated as different, so the prefix `GET` doesn't match a title that starts with `Get`.
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "allowedPrefixes": ["GET", "POST"]
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    ///
    /// ```js
    /// test("Returns the list of users", () => {});
    /// ```
    ///
    /// #### Valid
    ///
    /// ```js
    /// test("GET /users returns the list of users", () => {});
    /// describe("POST /users", () => {});
    /// ```
    UseLowercaseTestTitle,
    biome,
    nursery,
    suggestion,
    config = UseLowercaseTestTitleConfig,
    version = "0.2.0",
    short_description = "Require test and test suite titles to start with a lowercase letter.",
);

impl Rule for UseLowercaseTestTitle {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useLowercaseTestTitle", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useLowercaseTestTitle", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

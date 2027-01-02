use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseTemplate(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Prefer template literals over string concatenation.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const s = foo + "baz";
    /// ```
    ///
    /// ```js
    /// const s = 1 + 2 + "foo" + 3;
    /// ```
    ///
    /// ```js
    /// const s = 1 * 2 + "foo";
    /// ```
    ///
    /// ```js
    /// const s = 1 + "foo" + 2 + "bar" + "baz" + 3;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// let s = "foo" + "bar" + `baz`;
    /// ```
    ///
    /// ```js
    /// let s = `value: ${1}`;
    /// ```
    UseTemplate,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Prefer template literals over string concatenation.",
);

impl Rule for UseTemplate {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useTemplate", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useTemplate", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

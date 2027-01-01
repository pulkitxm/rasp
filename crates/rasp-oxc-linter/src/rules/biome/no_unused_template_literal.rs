use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUnusedTemplateLiteral(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow template literals if interpolation and special-character handling are not needed
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const foo = `bar`
    /// ```
    ///
    /// ```js
    /// const foo = `bar `
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// const foo = `bar
    /// has newline`;
    /// ```
    ///
    /// ```js
    /// const foo = `"bar"`
    /// ```
    ///
    /// ```js
    /// const foo = `'bar'`
    /// ```
    NoUnusedTemplateLiteral,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description =
        "Disallow template literals if interpolation and special-character handling are not needed",
);

impl Rule for NoUnusedTemplateLiteral {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUnusedTemplateLiteral", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUnusedTemplateLiteral", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

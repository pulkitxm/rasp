use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoRedundantDefaultExport(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Checks if a default export exports the same symbol as a named export.
    ///
    /// ### Why is this bad?
    ///
    /// This rule reports when a `default` export references the same identifier as a named export.
    /// Re-exports are out of scope.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// export const foo = 42;
    /// export default foo;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// export const foo = 42;
    /// export default 42;
    /// ```
    NoRedundantDefaultExport,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Checks if a default export exports the same symbol as a named export.",
);

impl Rule for NoRedundantDefaultExport {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noRedundantDefaultExport", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noRedundantDefaultExport", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

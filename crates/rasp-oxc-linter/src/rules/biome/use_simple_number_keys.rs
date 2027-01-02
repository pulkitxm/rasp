use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseSimpleNumberKeys(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow number literal object member names which are not base 10 or use underscore as separator.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// ({ 0x1: 1 });
    /// ```
    /// ```js
    /// ({ 11_1.11: "ee" });
    /// ```
    /// ```js
    /// ({ 0o1: 1 });
    /// ```
    /// ```js
    /// ({ 1n: 1 });
    /// ```
    /// ```js
    /// ({ 11_1.11: "ee" });
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// ({ 0: "zero" });
    /// ({ 122: "integer" });
    /// ({ 1.22: "floating point" });
    /// ({ 3.1e12: "floating point with e" });
    /// ```
    UseSimpleNumberKeys,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow number literal object member names which are not base 10 or use underscore as separator.",
);

impl Rule for UseSimpleNumberKeys {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useSimpleNumberKeys", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useSimpleNumberKeys", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

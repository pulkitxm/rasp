use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseLiteralKeys(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce the usage of a literal access to properties over computed property access.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// a.b["c"];
    /// ```
    ///
    /// ```js
    /// a.c[`d`]
    /// ```
    ///
    /// ```js
    /// a.c[`d`] = "something"
    /// ```
    ///
    /// ```js
    /// a = {
    /// 	['b']: d
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// a["c" + "d"];
    /// a[d.c];
    /// ```
    UseLiteralKeys,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description =
        "Enforce the usage of a literal access to properties over computed property access.",
);

impl Rule for UseLiteralKeys {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useLiteralKeys", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useLiteralKeys", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

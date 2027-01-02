use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseArraySome(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Prefer `Array.prototype.some()` over verbose existence checks.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// array.filter(predicate).length > 0;
    /// ```
    ///
    /// ```js
    /// array.findIndex(predicate) !== -1;
    /// ```
    ///
    /// ```js
    /// if (array.find(predicate)) {}
    /// ```
    ///
    /// ```js
    /// array.find(predicate) != null;
    /// ```
    ///
    /// ```js
    /// array.findLastIndex(predicate) !== -1;
    /// ```
    ///
    /// ```js
    /// if (array.findLast(predicate)) {}
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// array.some(predicate);
    /// ```
    UseArraySome,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Prefer `Array.prototype.some()` over verbose existence checks.",
);

impl Rule for UseArraySome {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useArraySome", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useArraySome", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoDuplicateParameters(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    ///  Disallow duplicate function parameter name.
    ///
    /// ### Why is this bad?
    ///
    /// If more than one parameter has the same name in a function definition,
    /// the last occurrence overrides the preceding occurrences.
    /// A duplicated name might be a typing error.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// var f = function(a, b, b) {}
    /// ```
    ///
    /// ```js
    /// function b(a, b, b) {}
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// function i(i, b, c) {}
    /// var j = function (j, b, c) {};
    /// function k({ k, b }, { c, d }) {}
    /// function l([, l]) {}
    /// function foo([[a, b], [c, d]]) {}
    /// ```
    NoDuplicateParameters,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow duplicate function parameter name.",
);

impl Rule for NoDuplicateParameters {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noDuplicateParameters", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noDuplicateParameters", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

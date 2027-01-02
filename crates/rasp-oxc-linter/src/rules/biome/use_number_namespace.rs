use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseNumberNamespace(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Use the `Number` properties instead of global ones.
    ///
    /// ### Why is this bad?
    ///
    /// _ES2015_ moved some globals into the `Number` properties for consistency.
    ///
    /// The rule doesn't report the globals `isFinite` and `isNaN` because they have a slightly different behavior to their corresponding `Number`'s properties `Number.isFinite` and `Number.isNaN`.
    /// You can use the dedicated rules [noGlobalIsFinite](https://biomejs.dev/linter/rules/no-global-is-finite/) and  [noGlobalIsNan](https://biomejs.dev/linter/rules/no-global-is-nan/) to enforce the use of `Number.isFinite` and `Number.isNaN`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// parseInt("1"); // true
    /// ```
    ///
    /// ```js
    /// parseFloat("1.1"); // true
    /// ```
    ///
    /// ```js
    /// NaN; // true
    /// ```
    ///
    /// ```js
    /// Infinity; // true
    /// ```
    ///
    /// ```js
    /// -Infinity; // true
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// Number.parseInt("1"); // false
    /// ```
    ///
    /// ```js
    /// Number.parseFloat("1.1"); // false
    /// ```
    ///
    /// ```js
    /// Number.NaN; // false
    /// ```
    ///
    /// ```js
    /// Number.POSITIVE_INFINITY; // false
    /// ```
    ///
    /// ```js
    /// Number.NEGATIVE_INFINITY; // false
    /// ```
    UseNumberNamespace,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Use the `Number` properties instead of global ones.",
);

impl Rule for UseNumberNamespace {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useNumberNamespace", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useNumberNamespace", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

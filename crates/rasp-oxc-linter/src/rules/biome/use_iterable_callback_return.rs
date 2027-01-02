use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseIterableCallbackReturn(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct UseIterableCallbackReturnConfig {
    /// Whether a callback may return nothing with a bare `return`. The default is false.
    allow_implicit: Option<bool>,
    /// Whether a `forEach` callback that returns a value is reported. The default is true.
    check_for_each: Option<bool>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce consistent return values in iterable callbacks.
    ///
    /// ### Why is this bad?
    ///
    /// This rule ensures that callbacks passed to certain iterable methods either always return a
    /// value or never return a value, depending on the method's requirements.
    ///
    /// Note that async and generator callbacks are ignored as they always return `Promise` or
    /// `Generator` respectively.
    ///
    /// ## Methods and Their Requirements
    ///
    /// The following methods require a return in their callback:
    ///
    /// - `every`
    /// - `filter`
    /// - `find`
    /// - `findIndex`
    /// - `findLast`
    /// - `findLastIndex`
    /// - `flatMap`
    /// - `map`
    /// - `reduce`
    /// - `reduceRight`
    /// - `some`
    /// - `sort`
    /// - `toSorted`
    /// - `from` (when called on `Array`)
    ///
    /// A return value is disallowed in the method `forEach`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// [].map(() => {
    ///     // Missing return value
    /// });
    /// ```
    ///
    /// ```js
    /// [].forEach(() => {
    ///     // No return value, which is correct
    /// });
    /// ```
    ///
    /// ```js
    /// [].filter(() => {
    ///     // Missing required return value
    /// });
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// [].map(() => {
    ///     return 1; // Correctly returns a value
    /// });
    /// ```
    ///
    /// ```js
    /// [].forEach(() => void null); // Void return value, which doesn't trigger the rule
    /// ```
    ///
    /// ### Options
    ///
    /// ### `checkForEach`
    ///
    /// **Since `v2.4.0`**
    ///
    /// Default: `true`
    ///
    /// When set to `false`, the rule will skip `forEach` callbacks that return a value.
    ///
    /// ### Examples
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "checkForEach": false
    ///     }
    /// }
    /// ```
    ///
    /// ```js
    /// [1, 2, 3].forEach((el) => {
    ///     return el * 2;
    /// });
    /// ```
    ///
    /// When `checkForEach` is `false`, the above code will not trigger any diagnostic.
    ///
    /// ### `allowImplicit`
    ///
    /// **Since `v2.5.0`**
    ///
    /// Default: `false`
    ///
    /// When set to `true`, allows callbacks to implicitly return `undefined`
    /// using `return;`. This is useful for patterns like `.filter(Boolean)`
    /// chaining where some callbacks intentionally return `undefined`.
    ///
    /// ### Examples
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "allowImplicit": true
    ///     }
    /// }
    /// ```
    ///
    /// ```js
    /// ;[1, 2, 3].map((it) => {
    ///     if (it % 2 === 0) {
    ///         return it;
    ///     }
    ///     if (it > 2) {
    ///         return it ** 2;
    ///     }
    ///     return;
    /// }).filter(Boolean);
    /// ```
    UseIterableCallbackReturn,
    biome,
    nursery,
    config = UseIterableCallbackReturnConfig,
    version = "0.2.0",
    short_description = "Enforce consistent return values in iterable callbacks.",
);

impl Rule for UseIterableCallbackReturn {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useIterableCallbackReturn", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useIterableCallbackReturn", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

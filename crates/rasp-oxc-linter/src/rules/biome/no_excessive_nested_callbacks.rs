use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoExcessiveNestedCallbacks(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct NoExcessiveNestedCallbacksConfig {
    /// How deep callbacks may be nested. The default is 5.
    max: Option<u8>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce a maximum depth that callbacks can be nested.
    ///
    /// ### Why is this bad?
    ///
    /// Deeply nested callbacks make asynchronous control flow difficult to read and follow.
    /// This rule reports callback functions nested beyond the configured limit.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// foo1(function () {
    ///     foo2(function () {
    ///         foo3(function () {
    ///             foo4(function () {
    ///                 foo5(function () {
    ///                     foo6(function () {});
    ///                 });
    ///             });
    ///         });
    ///     });
    /// });
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// foo1(handleFoo1);
    ///
    /// function handleFoo1() {
    ///     foo2(handleFoo2);
    /// }
    /// ```
    ///
    /// ### Options
    ///
    /// ### max
    ///
    /// The maximum callback nesting depth allowed (default: 5).
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "max": 3
    ///     }
    /// }
    /// ```
    ///
    /// #### Invalid
    /// ```js
    /// foo1(function () {
    ///     foo2(function () {
    ///         foo3(function () {
    ///             foo4(function () {});
    ///         });
    ///     });
    /// });
    /// ```
    ///
    /// #### Valid
    /// ```js
    /// foo1(function () {
    ///     foo2(function () {
    ///         foo3(function () {});
    ///     });
    /// });
    /// ```
    NoExcessiveNestedCallbacks,
    biome,
    nursery,
    config = NoExcessiveNestedCallbacksConfig,
    version = "0.2.0",
    short_description = "Enforce a maximum depth that callbacks can be nested.",
);

impl Rule for NoExcessiveNestedCallbacks {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noExcessiveNestedCallbacks", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noExcessiveNestedCallbacks", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

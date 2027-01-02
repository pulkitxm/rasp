use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoRestrictedGlobals(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct NoRestrictedGlobalsConfig {
    /// The globals to report, each with the message to show.
    denied_globals: Option<std::collections::BTreeMap<String, String>>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// This rule allows you to specify global variable names that you don’t want to use in your application.
    ///
    /// ### Why is this bad?
    ///
    /// References to the global identifiers `error` and `event` are always disallowed by this rule.
    ///
    /// > Disallowing usage of specific global variables can be useful if you want to allow a set of
    /// global variables by enabling an environment but still want to disallow some of those.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// console.log(event)
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    /// ```js
    /// function f(event) {
    ///     console.log(event)
    /// }
    /// ```
    /// ### Options
    ///
    /// Use the options to specify additional globals that you want to restrict in your
    /// source code.
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "deniedGlobals": {
    ///             "$": "jQuery is not allowed. Use native DOM manipulation instead.",
    ///             "MooTools": "Do not use MooTools, use MeowTools instead."
    ///         }
    ///     }
    /// }
    /// ```
    ///
    /// In the example above, the rule will emit a diagnostics if tried to use `$` or `MooTools` without
    /// creating a local variable.
    NoRestrictedGlobals,
    biome,
    nursery,
    config = NoRestrictedGlobalsConfig,
    version = "0.2.0",
    short_description = "This rule allows you to specify global variable names that you don’t want to use in your application.",
);

impl Rule for NoRestrictedGlobals {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noRestrictedGlobals", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noRestrictedGlobals", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

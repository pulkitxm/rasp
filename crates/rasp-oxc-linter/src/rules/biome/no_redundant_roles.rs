use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoRedundantRoles(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct NoRedundantRolesConfig {
    /// Elements whose redundant role is not reported.
    ignore_elements: Option<Vec<String>>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce explicit `role` property is not the same as implicit/default role property on an element.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <article role='article'></article>
    /// ```
    ///
    /// ```jsx
    /// <button role='button'></button>
    /// ```
    ///
    /// ```jsx
    /// <h1 role='heading' aria-level='1'>title</h1>
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <article role='presentation'></article>
    /// ```
    ///
    /// ```jsx
    /// <Button role='button'></Button>
    /// ```
    ///
    /// ```jsx
    /// <span></span>
    /// ```
    ///
    /// ### Options
    ///
    /// ### `ignoreElements`
    ///
    /// An array of element names that the rule ignores. The comparison is case-insensitive.
    ///
    /// Default: `[]`
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "ignoreElements": ["button"]
    ///     }
    /// }
    /// ```
    ///
    /// ```jsx
    /// <button role='button'></button>
    /// ```
    NoRedundantRoles,
    biome,
    nursery,
    suggestion,
    config = NoRedundantRolesConfig,
    version = "0.2.0",
    short_description = "Enforce explicit `role` property is not the same as implicit/default role property on an element.",
);

impl Rule for NoRedundantRoles {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noRedundantRoles", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noRedundantRoles", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

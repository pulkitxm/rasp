use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseNodeAssertStrict(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Prefer `node:assert/strict` over `node:assert`.
    ///
    /// ### Why is this bad?
    ///
    /// The strict module exposes the same assertion API, but legacy methods such as `equal()` and
    /// `deepEqual()` use strict comparison behavior. This avoids surprising results caused by
    /// automatic type conversion.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// import * as assert from "node:assert"
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// import * as assert from "node:assert/strict"
    /// ```
    UseNodeAssertStrict,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Prefer `node:assert/strict` over `node:assert`.",
);

impl Rule for UseNodeAssertStrict {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useNodeAssertStrict", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useNodeAssertStrict", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

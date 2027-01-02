use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoDeprecatedImports(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Restrict imports of deprecated exports.
    ///
    /// ### Why is this bad?
    ///
    /// This rule flags any imports for symbols (such as types, functions, or
    /// anything else that can be imported), that are documented with a JSDoc
    /// comment that contains an "@deprecated" annotation.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// import { oldUtility } from "./utils.js";
    /// ```
    ///
    /// ```js
    /// /**
    ///  * @deprecated
    ///  */
    /// export function oldUtility() {}
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// import { newUtility, oldUtility } from "./utils.js";
    /// ```
    ///
    /// ```js
    /// export function newUtility() {}
    ///
    /// // @deprecated (this is not a JSDoc comment)
    /// export function oldUtility() {}
    /// ```
    NoDeprecatedImports,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Restrict imports of deprecated exports.",
);

impl Rule for NoDeprecatedImports {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noDeprecatedImports", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noDeprecatedImports", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

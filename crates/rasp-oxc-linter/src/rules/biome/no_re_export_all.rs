use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoReExportAll(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Avoid re-export all.
    ///
    /// ### Why is this bad?
    ///
    /// Deeply nested import chains in modular projects, where a barrel file imports another barrel file, can lead to increased load times and complexity.
    /// This structure results in the unnecessary loading of many modules, significantly impacting performance in large-scale applications.
    /// Additionally, it complicates the codebase, making it difficult to navigate and understand the project's dependency graph.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// export * from "foo";
    /// ```
    ///
    /// ```js
    /// export * as foo from "foo";
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// export { foo } from "foo";
    /// ```
    ///
    /// ```ts
    /// export type * from "foo";
    /// export type * as bar from "bar";
    /// ```
    NoReExportAll,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Avoid re-export all.",
);

impl Rule for NoReExportAll {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noReExportAll", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noReExportAll", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

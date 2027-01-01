use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoBarrelFile(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow the use of barrel file.
    ///
    /// ### Why is this bad?
    ///
    /// A barrel file is a file that re-exports all of the exports from other files in a directory.
    /// This structure results in the unnecessary loading of many modules, significantly impacting performance in large-scale applications.
    /// Additionally, it complicates the codebase, making it difficult to navigate and understand the project's dependency graph.
    /// This rule ignores .d.ts files and type-only exports.
    ///
    /// For a more detailed explanation, check out https://marvinh.dev/blog/speeding-up-javascript-ecosystem-part-7/
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// export * from "foo";
    /// export * from "bar";
    /// ```
    ///
    /// ```js
    /// export { foo } from "foo";
    /// export { bar } from "bar";
    /// ```
    ///
    /// ```js
    /// export { default as module1 } from "./module1";
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```ts
    /// export type * from "foo";
    /// export type { foo } from "foo";
    /// ```
    NoBarrelFile,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow the use of barrel file.",
);

impl Rule for NoBarrelFile {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noBarrelFile", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noBarrelFile", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

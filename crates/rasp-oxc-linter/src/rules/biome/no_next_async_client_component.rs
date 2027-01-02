use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoNextAsyncClientComponent(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Prevent client components from being async functions.
    ///
    /// ### Why is this bad?
    ///
    /// This rule prevents the use of async functions for client components in Next.js applications.
    /// Client components marked with "use client" directive should not be async as this can cause
    /// hydration mismatches, break component rendering lifecycle, and lead to unexpected behavior
    /// with React's concurrent features.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// "use client";
    ///
    /// export default async function MyComponent() {
    ///   return <div>Hello</div>;
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// "use client";
    ///
    /// export default function MyComponent() {
    ///   return <div>Hello</div>;
    /// }
    /// ```
    ///
    /// ```jsx
    /// // No "use client" directive - server component can be async
    /// export default async function ServerComponent() {
    ///   const data = await fetch('/api/data');
    ///   return <div>{data}</div>;
    /// }
    /// ```
    NoNextAsyncClientComponent,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Prevent client components from being async functions.",
);

impl Rule for NoNextAsyncClientComponent {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noNextAsyncClientComponent", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noNextAsyncClientComponent", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

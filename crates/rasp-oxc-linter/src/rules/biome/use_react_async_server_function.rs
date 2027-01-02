use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseReactAsyncServerFunction(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Require functions with the "use server" directive to be async.
    ///
    /// ### Why is this bad?
    ///
    /// Require Server Functions (functions in a file with a top-level `"use server"` directive or functions with their own `"use server"` directive) to be async.
    ///
    /// See the [React documentation](https://react.dev/reference/rsc/use-server) for more details.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <form
    ///   action={() => {
    ///     'use server';
    ///     // ...
    ///   }}
    /// >
    ///   // ...
    /// </form>
    /// ```
    ///
    /// ```js
    /// function serverFunction() {
    ///   'use server';
    ///   // ...
    /// }
    /// ```
    ///
    /// ```js
    /// 'use server';
    /// export function serverFunction() {
    ///   // ...
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <form
    ///   action={async () => {
    ///     'use server';
    ///     // ...
    ///   }}
    /// >
    ///   // ...
    /// </form>
    /// ```
    ///
    /// ```js
    /// async function serverFunction() {
    ///   'use server';
    ///   // ...
    /// }
    /// ```
    ///
    /// ```js
    /// 'use server';
    /// export async function serverFunction() {
    ///   // ...
    /// }
    /// ```
    UseReactAsyncServerFunction,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Require functions with the 'use server' directive to be async.",
);

impl Rule for UseReactAsyncServerFunction {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useReactAsyncServerFunction", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useReactAsyncServerFunction", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoRedeclare(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow variable, function, class, and type redeclarations in the same scope.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// var a = 3;
    /// var a = 10;
    /// ```
    ///
    /// ```js
    /// let a = 3;
    /// let a = 10;
    /// ```
    ///
    /// ```js
    /// function f() {}
    /// function f() {}
    /// ```
    ///
    /// ```js
    /// class C {
    ///     static {
    ///         var c = 3;
    ///         var c = 10;
    ///     }
    /// }
    /// ```
    ///
    /// ```ts
    /// type Person = { name: string; }
    /// class Person { name: string; }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// var a = 3;
    /// a = 10;
    /// ```
    ///
    /// ```ts
    /// class Foo {
    ///     bar(a: A);
    ///     bar(a: A, b: B);
    ///     bar(a: A, b: B) {}
    /// }
    /// ```
    NoRedeclare,
    biome,
    nursery,
    version = "0.2.0",
    short_description =
        "Disallow variable, function, class, and type redeclarations in the same scope.",
);

impl Rule for NoRedeclare {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noRedeclare", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noRedeclare", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

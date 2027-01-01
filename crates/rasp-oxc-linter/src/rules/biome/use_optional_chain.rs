use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseOptionalChain(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce using concise optional chain instead of chained logical expressions.
    ///
    /// ### Why is this bad?
    ///
    /// TypeScript 3.7 introduced support for the optional chain operator, which was later standardized and included in the ECMAScript specification.
    /// This operator allows you to safely access properties and methods on objects when they are potentially `null` or `undefined`.
    /// The optional chain operator only chains when the property value is `null` or `undefined`.
    /// It is much safer than relying upon logical operator chaining; which chains on any truthy value.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// foo && foo.bar && foo.bar.baz && foo.bar.baz.buzz
    /// ```
    ///
    /// ```js
    /// foo.bar && foo.bar.baz.buzz
    /// ```
    ///
    /// ```js
    /// foo !== undefined && foo.bar != undefined && foo.bar.baz !== null && foo.bar.baz.buzz
    /// ```
    ///
    /// ```js
    /// ((foo || {}).bar || {}).baz;
    /// ```
    ///
    /// ```js
    /// (await (foo1 || {}).foo2 || {}).foo3;
    /// ```
    ///
    /// ```ts
    /// (((typeof x) as string) || {}).bar;
    /// ```
    ///
    /// ```js
    /// !foo || !foo.bar
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// foo && bar;
    /// ```
    /// ```js
    /// foo || {};
    /// ```
    ///
    /// ```js
    /// (foo = 2 || {}).bar;
    /// ```
    ///
    /// ```js
    /// foo || foo.bar;
    /// ```
    ///
    /// ```js
    /// foo["some long"] && foo["some long string"].baz
    /// ```
    UseOptionalChain,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description =
        "Enforce using concise optional chain instead of chained logical expressions.",
);

impl Rule for UseOptionalChain {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useOptionalChain", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useOptionalChain", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

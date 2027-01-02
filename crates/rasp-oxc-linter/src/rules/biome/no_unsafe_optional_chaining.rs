use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUnsafeOptionalChaining(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow optional chaining where `undefined` is not a valid result.
    ///
    /// ### Why is this bad?
    ///
    /// When the value before `?.` is `null` or `undefined`, JavaScript stops evaluating that chain
    /// and returns `undefined`. Calling that result, reading another property from it, or using it
    /// where an object is required can then throw a `TypeError`.
    ///
    /// Parentheses end the protection of an optional chain. For example, `(object?.property).name`
    /// still tries to read `name` when `object?.property` produces `undefined`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// 1 in obj?.foo;
    /// ```
    ///
    /// ```cjs
    /// with (obj?.foo);
    /// ```
    ///
    /// ```js
    /// for (bar of obj?.foo);
    /// ```
    ///
    /// ```js
    /// bar instanceof obj?.foo;
    /// ```
    ///
    /// ```js
    /// const { bar } = obj?.foo;
    /// ```
    ///
    /// ```js
    /// (obj?.foo)();
    /// ```
    ///
    /// ```js
    /// (baz?.bar).foo;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// (obj?.foo)?.();
    /// obj?.foo();
    /// (obj?.foo ?? bar)();
    /// obj?.foo.bar;
    /// obj.foo?.bar;
    /// foo?.()?.bar;
    /// ```
    NoUnsafeOptionalChaining,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow optional chaining where `undefined` is not a valid result.",
);

impl Rule for NoUnsafeOptionalChaining {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUnsafeOptionalChaining", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUnsafeOptionalChaining", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

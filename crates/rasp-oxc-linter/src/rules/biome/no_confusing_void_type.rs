use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoConfusingVoidType(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow `void` type outside of generic or return types.
    ///
    /// ### Why is this bad?
    ///
    /// `void` in TypeScript refers to a function return that is meant to be ignored.
    /// Attempting to use a void type outside of a return type or a type parameter is often a sign of programmer error.
    /// `void` can also be misleading for other developers even if used correctly.
    ///
    /// > The `void` type means cannot be mixed with any other types, other than `never`, which accepts all types.
    /// > If you think you need this then you probably want the `undefined` type instead.
    ///
    /// The code action suggests using `undefined` instead of `void`.
    /// It is unsafe because a variable with the `void` type cannot be assigned to a variable with the `undefined` type.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```ts
    /// let foo: void;
    /// ```
    ///
    /// ```ts
    /// function logSomething(thing: void) {}
    /// ```
    ///
    /// ```ts
    /// interface Interface {
    ///     prop: void;
    /// }
    /// ```
    ///
    /// ```ts
    /// type PossibleValues = number | void;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```ts
    /// function foo(): void {};
    /// ```
    ///
    /// ```ts
    /// function doSomething(this: void) {}
    /// ```
    ///
    /// ```ts
    /// function printArg<T = void>(arg: T) {}
    /// ```
    NoConfusingVoidType,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Disallow `void` type outside of generic or return types.",
);

impl Rule for NoConfusingVoidType {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noConfusingVoidType", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noConfusingVoidType", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

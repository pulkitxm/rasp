use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoImplicitAnyLet(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow use of implicit `any` type on variable declarations.
    ///
    /// ### Why is this bad?
    ///
    /// TypeScript variable declaration without any type annotation and initialization have the `any` type.
    /// The any type in TypeScript is a dangerous “escape hatch” from the type system.
    /// Using any disables many type checking rules and is generally best used only as a last resort or when prototyping code.
    /// TypeScript’s [`--noImplicitAny` compiler option](https://www.typescriptlang.org/tsconfig#noImplicitAny) doesn't report this case.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```ts
    /// var a;
    /// a = 2;
    /// ```
    ///
    /// ```ts
    /// let b;
    /// b = 1
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```ts
    /// var a = 1;
    /// let a:number;
    /// var b: number
    /// var b =10;
    /// ```
    NoImplicitAnyLet,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow use of implicit `any` type on variable declarations.",
);

impl Rule for NoImplicitAnyLet {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noImplicitAnyLet", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noImplicitAnyLet", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

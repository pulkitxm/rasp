use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoEmptyInterface(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow the declaration of empty interfaces.
    ///
    /// ### Why is this bad?
    ///
    /// An empty interface in TypeScript does very little: any non-nullable value is assignable to `{}`.
    /// Using an empty interface is often a sign of programmer error, such as misunderstanding the concept of `{}` or forgetting to fill in fields.
    ///
    /// The rule ignores empty interfaces that `extends` one or multiple types.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```ts
    /// interface A {}
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```ts
    /// interface A {
    ///   prop: string;
    /// }
    ///
    /// // Allow empty interfaces that extend a type.
    /// interface B extends A {}
    ///
    /// // Allow empty interfaces in ambient modules
    /// declare module "mod" {
    ///   interface C {}
    /// }
    /// ```
    NoEmptyInterface,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow the declaration of empty interfaces.",
);

impl Rule for NoEmptyInterface {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noEmptyInterface", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noEmptyInterface", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoEvolvingTypes(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow variables from evolving into `any` type through reassignments.
    ///
    /// ### Why is this bad?
    ///
    /// In TypeScript, variables without explicit type annotations can evolve their types based on subsequent assignments.
    ///
    /// When  TypeScript's [noImplicitAny](https://www.typescriptlang.org/tsconfig/#noImplicitAny) is disabled,
    /// variables without explicit type annotations have implicitly the type `any`.
    /// Just like the `any` type, evolved `any` types disable many type-checking rules and should be avoided to maintain strong type safety.
    /// This rule prevents such cases by ensuring variables do not evolve into `any` type, encouraging explicit type annotations and controlled type evolutions.
    ///
    /// If you enabled TypeScript's [noImplicitAny](https://www.typescriptlang.org/tsconfig/#noImplicitAny) and want to benefit of evolving types,
    /// then we recommend to disable this rule.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```ts
    /// let a;
    /// ```
    ///
    /// ```ts
    /// const b = [];
    /// ```
    ///
    /// ```ts
    /// let c = null;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```ts
    /// let a: number;
    /// let b = 1;
    /// var c : string;
    /// var d = "abn";
    /// const e: never[] = [];
    /// const f = [null];
    /// const g = ['1'];
    /// const h = [1];
    /// let workspace: Workspace | null = null;
    /// ```
    NoEvolvingTypes,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow variables from evolving into `any` type through reassignments.",
);

impl Rule for NoEvolvingTypes {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noEvolvingTypes", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noEvolvingTypes", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

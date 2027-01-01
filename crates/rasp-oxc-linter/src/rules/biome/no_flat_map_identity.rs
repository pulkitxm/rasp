use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoFlatMapIdentity(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow to use unnecessary callback on `flatMap`.
    ///
    /// ### Why is this bad?
    ///
    /// To achieve the same result (flattening an array) more concisely and efficiently, you should use `flat` instead.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// array.flatMap((arr) => arr);
    /// ```
    ///
    /// ```js
    /// array.flatMap((arr) => {return arr});
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// array.flatMap((arr) => arr * 2);
    /// ```
    NoFlatMapIdentity,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Disallow to use unnecessary callback on `flatMap`.",
);

impl Rule for NoFlatMapIdentity {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noFlatMapIdentity", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noFlatMapIdentity", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

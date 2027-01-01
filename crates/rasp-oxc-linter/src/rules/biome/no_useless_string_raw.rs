use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUselessStringRaw(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow unnecessary `String.raw` function in template string literals without any escape sequence.
    ///
    /// ### Why is this bad?
    ///
    /// `String.raw` is useless when contains a raw string without any escape-like sequence.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// String.raw`a`;
    /// ```
    ///
    /// ```js
    /// String.raw`a ${v}`;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// String.raw`\n ${a}`;
    /// ```
    ///
    /// ```js
    /// String.raw`\n`;
    /// ```
    NoUselessStringRaw,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow unnecessary `String.raw` function in template string literals without any escape sequence.",
);

impl Rule for NoUselessStringRaw {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUselessStringRaw", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUselessStringRaw", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

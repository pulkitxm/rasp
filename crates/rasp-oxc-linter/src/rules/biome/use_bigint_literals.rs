use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseBigintLiterals(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce the use of bigint literals over the `BigInt()` constructor.
    ///
    /// ### Why is this bad?
    ///
    /// A bigint literal with the `n` suffix is more concise than calling `BigInt()`
    /// with a number or string literal, and it is evaluated at parse time rather than
    /// converted at runtime.
    ///
    /// The rule only reports calls whose argument is a number or string literal that
    /// can be expressed as a bigint literal. Calls with a computed argument are ignored.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const bigint = BigInt(1);
    /// ```
    ///
    /// ```js
    /// const large = BigInt("9007199254740993");
    /// ```
    ///
    /// ```js
    /// const hex = BigInt("0xFF");
    /// ```
    ///
    /// ```js
    /// const negative = BigInt(-1);
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// const bigint = 1n;
    /// const large = 9007199254740993n;
    /// const hex = 0xFFn;
    /// const computed = BigInt(getSomeNumber());
    /// const fraction = BigInt(1.5);
    /// ```
    UseBigintLiterals,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Enforce the use of bigint literals over the `BigInt()` constructor.",
);

impl Rule for UseBigintLiterals {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useBigintLiterals", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useBigintLiterals", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

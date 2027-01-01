use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoStringCaseMismatch(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow comparison of expressions modifying the string case with non-compliant value.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// if (s.toUpperCase() === "Abc") {}
    /// ```
    ///
    /// ```js
    /// while (s.toLowerCase() === "Abc") {}
    /// ```
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// if (s.toUpperCase() === "ABC") {}
    /// while (s.toLowerCase() === "abc") {}
    /// for (;s.toLocaleLowerCase() === "ABC";) {}
    /// while (s.toLocaleUpperCase() === "abc") {}
    /// for (let s = "abc"; s === "abc"; s = s.toUpperCase()) {}
    /// ```
    NoStringCaseMismatch,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description =
        "Disallow comparison of expressions modifying the string case with non-compliant value.",
);

impl Rule for NoStringCaseMismatch {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noStringCaseMismatch", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noStringCaseMismatch", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoOctalEscape(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow octal escape sequences in string literals
    ///
    /// ### Why is this bad?
    ///
    /// As of the ECMAScript 5 specification, octal escape sequences in string literals are deprecated and should not be used.
    /// Unicode escape sequences should be used instead.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const foo = "Copyright \251";
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// const foo = "Copyright \u00A9"; // unicode escape
    /// const bar = "Copyright \xA9"; // hexadecimal escape
    /// ```
    NoOctalEscape,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow octal escape sequences in string literals",
);

impl Rule for NoOctalEscape {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noOctalEscape", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noOctalEscape", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

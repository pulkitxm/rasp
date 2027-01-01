use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUnnecessaryTemplateExpression(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow unnecessary template expressions.
    ///
    /// ### Why is this bad?
    ///
    /// A template expression (or template literal) is unnecessary when it only contains
    /// string literal expressions that could be written as a regular string literal instead.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const a = `${'hello'}`;
    /// ```
    ///
    /// ```js
    /// const b = `${"world"}`;
    /// ```
    ///
    /// ```js
    /// const c = `${'hello'}${'world'}`;
    /// ```
    ///
    /// ```js
    /// const d = `prefix_${'suffix'}`;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// // Template with a non-string-literal expression
    /// const a = `${someVariable}`;
    /// ```
    ///
    /// ```js
    /// // Template with a non-string-literal interpolation mixed with text
    /// const b = `Hello, ${name}!`;
    /// ```
    ///
    /// ```js
    /// // Tagged templates are never flagged
    /// const c = html`${'foo'}`;
    /// ```
    ///
    /// ```js
    /// // Templates with newlines in the text part need the template syntax
    /// const d = `line one
    /// ${'line two'}`;
    /// ```
    NoUnnecessaryTemplateExpression,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow unnecessary template expressions.",
);

impl Rule for NoUnnecessaryTemplateExpression {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUnnecessaryTemplateExpression", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUnnecessaryTemplateExpression", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

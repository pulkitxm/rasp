use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoAssignInExpressions(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow assignments in expressions.
    ///
    /// ### Why is this bad?
    ///
    /// In expressions, it is common to mistype a comparison operator (such as `==`) as an assignment operator (such as `=`).
    /// Moreover, the use of assignments in expressions is confusing.
    /// Indeed, expressions are often considered as side-effect free.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```ts
    /// let a, b;
    /// a = (b = 1) + 1;
    /// ```
    ///
    /// ```ts
    /// let a;
    /// if (a = 1) {
    /// }
    /// ```
    ///
    /// ```ts
    /// function f(a) {
    ///     return a = 1;
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```ts
    /// let a;
    /// a = 1;
    /// ```
    ///
    /// ```ts
    /// let a = 0;
    /// const f = b => a += b;
    /// ```
    NoAssignInExpressions,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow assignments in expressions.",
);

impl Rule for NoAssignInExpressions {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noAssignInExpressions", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noAssignInExpressions", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

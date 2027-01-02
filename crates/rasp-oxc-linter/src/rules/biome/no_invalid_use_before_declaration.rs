use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoInvalidUseBeforeDeclaration(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow the use of variables, function parameters, classes, and enums before their declaration
    ///
    /// ### Why is this bad?
    ///
    /// JavaScript doesn't allow the use of block-scoped variables (`let`, `const`), function parameters, and classes before their declaration.
    /// Similarly TypeScript doesn't allow the use of enums before their declaration.
    /// A `ReferenceError` will be thrown with any attempt to access the variable or the parameter before its declaration.
    ///
    /// The rule also reports the use of variables declared with `var` before their declarations.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// function f() {
    ///     console.log(x);
    ///     let x;
    /// }
    /// ```
    ///
    /// ```js
    /// function f() {
    ///     console.log(x);
    ///     var x = 0;
    /// }
    /// ```
    ///
    /// ```js
    /// function f(a = b, b = 0) {}
    /// ```
    ///
    /// ```js
    /// new C();
    /// class C {}
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// f();
    /// function f() {}
    /// ```
    ///
    /// ```js
    /// // An export can reference a variable before its declaration.
    /// export { CONSTANT };
    /// const CONSTANT = 0;
    /// ```
    ///
    /// ```js
    /// function f() { return CONSTANT; }
    /// const CONSTANT = 0;
    /// ```
    ///
    /// ```ts
    /// function f() {
    ///     new C();
    /// }
    /// let c: C;
    /// class C {}
    /// ```
    NoInvalidUseBeforeDeclaration,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow the use of variables, function parameters, classes, and enums before their declaration",
);

impl Rule for NoInvalidUseBeforeDeclaration {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noInvalidUseBeforeDeclaration", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noInvalidUseBeforeDeclaration", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoVoidTypeReturn(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow returning a value from a function with the return type 'void'
    ///
    /// ### Why is this bad?
    ///
    /// 'void' signals the absence of value. The returned value is likely to be ignored by the caller.
    /// Thus, returning a value when the return type of function is 'void', is undoubtedly an error.
    ///
    /// Only returning without a value is allowed, as it’s a control flow statement.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```ts
    /// class A {
    ///     f(): void {
    ///         return undefined;
    ///     }
    /// }
    /// ```
    ///
    /// ```ts
    /// const a = {
    ///     f(): void {
    ///         return undefined;
    ///     }
    /// }
    /// ```
    ///
    /// ```ts
    /// function f(): void {
    ///     return undefined;
    /// }
    /// ```
    ///
    /// ```ts
    /// export default function(): void {
    ///     return undefined;
    /// }
    /// ```
    ///
    /// ```ts
    /// const g = (): void => {
    ///     return undefined;
    /// };
    /// ```
    ///
    /// ```ts
    /// const h = function(): void {
    ///     return undefined;
    /// };
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// class A {
    ///     f() {
    ///         return undefined;
    ///     }
    /// }
    /// ```
    ///
    /// ```ts
    /// class B {
    ///     f(): void {}
    /// }
    /// ```
    ///
    /// ```ts
    /// function f(): void {
    ///     return;
    /// }
    /// ```
    NoVoidTypeReturn,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow returning a value from a function with the return type 'void'",
);

impl Rule for NoVoidTypeReturn {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noVoidTypeReturn", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noVoidTypeReturn", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

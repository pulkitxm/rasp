use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseArrowFunction(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Use arrow functions over function expressions.
    ///
    /// ### Why is this bad?
    ///
    /// An arrow function expression is a compact alternative to a regular function expression,
    /// with an important distinction:
    /// `this` is not bound to the arrow function. It inherits `this` from its parent scope.
    ///
    /// This rule proposes turning all function expressions that are not generators (`function*`) and don't use `this` into arrow functions.
    ///
    /// This rule does not modify top-level function declarations ([discuss here](https://github.com/biomejs/biome/discussions/7108)).
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const z = function() {
    ///     return 0;
    /// }
    /// ```
    ///
    /// ```js
    /// const delegatedFetch = async function(url) {
    ///     return await fetch(url);
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// const f = function() {
    ///     return this.prop;
    /// }
    /// ```
    ///
    /// Named function expressions are ignored:
    ///
    /// ```js
    /// const z = function z() {
    ///     return 0;
    /// }
    /// ```
    ///
    /// Functions that reference the [arguments
    /// object](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Functions/arguments)
    /// are ignored because the arguments object is not available to arrow
    /// functions.
    ///
    /// ```js
    /// const q = function () {
    ///     return arguments[0];
    /// }
    /// ```
    ///
    /// Function expressions whose `prototype` is used are ignored,
    /// because arrow functions don't have a `prototype`:
    ///
    /// ```js
    /// const f = function () {};
    /// console.log(f.prototype.toString());
    /// ```
    ///
    /// Function expressions that declare the type of `this` are  also ignored:
    ///
    /// ```ts
    /// const z = function(this: A): number {
    ///     return 0;
    /// }
    /// ```
    ///
    /// ### See Also
    ///
    /// - [useConsistentFunctionStyle](https://biomejs.dev/linter/rules/use-consistent-function-style)
    UseArrowFunction,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Use arrow functions over function expressions.",
);

impl Rule for UseArrowFunction {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useArrowFunction", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useArrowFunction", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

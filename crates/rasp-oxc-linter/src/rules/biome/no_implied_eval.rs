use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoImpliedEval(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow the use of `eval()`-like methods.
    ///
    /// ### Why is this bad?
    ///
    /// The `eval()` function evaluates the passed string as a _JavaScript_ code.
    /// Calling `setTimeout`, `setInterval`, or `setImmediate` with a string argument,
    /// or using the global `Function` constructor, is an implied `eval()` because code
    /// is created from strings at runtime.
    ///
    /// Using implied `eval()` is considered a bad practice because:
    /// 1. It exposes your code to security risks and performance issues
    /// 2. The code is evaluated in the global scope rather than the local scope
    /// 3. It prevents the JavaScript engine from optimizing the code
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// setTimeout("alert('Hello world!');", 100);
    /// ```
    ///
    /// ```js
    /// setInterval("alert('Hello world!');", 100);
    /// ```
    ///
    /// ```js
    /// setImmediate("alert('Hello world!');");
    /// ```
    ///
    /// ```js
    /// window.setTimeout("count = 5", 10);
    /// ```
    ///
    /// ```js
    /// window.setInterval("foo = bar", 10);
    /// ```
    ///
    /// ```js
    /// Function("a", "b", "return a + b");
    /// ```
    ///
    /// ```js
    /// new Function("a", "b", "return a + b");
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// setTimeout(function() {
    ///     alert('Hello world!');
    /// }, 100);
    /// ```
    ///
    /// ```js
    /// setInterval(() => {
    ///     alert('Hello world!');
    /// }, 100);
    /// ```
    ///
    /// ```js
    /// // setTimeout is shadowed by a local variable
    /// function foo(setTimeout) {
    ///     setTimeout("alert('Hello world!');", 100);
    /// }
    /// ```
    ///
    /// ```js
    /// function foo(Function) {
    ///     Function("a", "b", "return a + b");
    /// }
    /// ```
    ///
    /// ### Resources
    ///
    /// - [MDN setTimeout() documentation](https://developer.mozilla.org/en-US/docs/Web/API/setTimeout#the_string_problem)
    /// - [MDN eval() documentation](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/eval#never_use_direct_eval!)
    NoImpliedEval,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow the use of `eval()`-like methods.",
);

impl Rule for NoImpliedEval {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noImpliedEval", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noImpliedEval", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

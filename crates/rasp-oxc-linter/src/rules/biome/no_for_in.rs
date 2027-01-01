use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoForIn(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow iterating using a for-in loop.
    ///
    /// ### Why is this bad?
    ///
    /// A for-in loop (`for (const i in o)`) iterates over the properties of an Object. While it is legal to use for-in loops with array values, it is not common. There are several potential bugs with this:
    ///
    /// 1. It iterates over all enumerable properties, including non-index ones and the entire prototype chain. For example, [`RegExp.prototype.exec`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/RegExp/exec) returns an array with additional properties, and `for-in` will iterate over them. Some libraries or even your own code may add additional methods to `Array.prototype` (either as polyfill or as custom methods), and if not done properly, they may be iterated over as well.
    /// 2. It skips holes in the array. While sparse arrays are rare and advised against, they are still possible and your code should be able to handle them.
    /// 3. The "index" is returned as a string, not a number. This can be caught by TypeScript, but can still lead to subtle bugs.
    ///
    /// You may have confused for-in with for-of, which iterates over the elements of the array. If you actually need the index, use a regular `for` loop or the `forEach` method.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// for (const i in array) {
    ///   console.log(i, array[i]);
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// for (const value of array) {
    ///   console.log(value);
    /// }
    /// ```
    /// ```js
    /// for (let i = 0; i < array.length; i += 1) {
    ///   console.log(i, array[i]);
    /// }
    /// ```
    /// ```js
    /// array.forEach((value, i) => {
    ///   console.log(i, value);
    /// });
    /// ```
    /// ```js
    /// for (const [i, value] of array.entries()) {
    ///   console.log(i, value);
    /// }
    /// ```
    NoForIn,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow iterating using a for-in loop.",
);

impl Rule for NoForIn {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noForIn", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noForIn", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

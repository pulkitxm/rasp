use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoDelete(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow the use of the `delete` operator.
    ///
    /// ### Why is this bad?
    ///
    /// The `delete` operator enables the removal of a property from an object.
    ///
    /// The `delete` operator should be avoided because it [can prevent some optimizations of _JavaScript_ engines](https://webkit.org/blog/10298/inline-caching-delete/).
    /// Moreover, it can lead to unexpected results.
    /// For instance, deleting an array element [does not change the length of the array](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Operators/delete#deleting_array_elements).
    ///
    /// The only legitimate use of `delete` is on an object that behaves like a _map_.
    /// To allow this pattern, this rule does not report `delete` on computed properties that are not literal values.
    /// Consider using [Map](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/Map) instead of an object.
    /// An exception is [`delete process.env.NAME`](https://nodejs.org/api/process.html#processenv),
    /// which Node.js documents as the way to remove environment variables.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const arr = [1, 2, 3];
    /// delete arr[0];
    /// ```
    ///
    /// ```js
    /// const obj = {a: {b: {c: 123}}};
    /// delete obj.a.b.c;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// const foo = new Set([1,2,3]);
    /// foo.delete(1);
    /// ```
    ///
    /// ```js
    /// const map = Object.create(null);
    /// const key = "key"
    /// map[key] = "value"
    /// delete map[key];
    /// ```
    ///
    /// ```js
    /// let x = 5;
    /// delete f(); // uncovered by this rule.
    /// ```
    ///
    /// ```js
    /// delete process.env.FOO;
    /// ```
    NoDelete,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Disallow the use of the `delete` operator.",
);

impl Rule for NoDelete {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noDelete", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noDelete", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

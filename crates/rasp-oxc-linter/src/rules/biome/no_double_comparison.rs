use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoDoubleComparison(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow two comparisons of the same values that can be combined into one.
    ///
    /// ### Why is this bad?
    ///
    /// When `||` or `&&` joins two comparisons of the same two values, a single comparison
    /// often means the same thing. For example, `x === y || x < y` is the same as `x <= y`.
    /// A single comparison is shorter, easier to read, and evaluates each value only once.
    ///
    /// The values can appear in either order: `x === y || y < x` is the same as `x >= y`.
    ///
    /// The rule reports these pairs:
    ///
    /// | Code | Combined |
    /// | --- | --- |
    /// | `x === y \|\| x < y` | `x <= y` |
    /// | `x === y \|\| x > y` | `x >= y` |
    /// | `x < y \|\| x > y` | `x !== y` |
    /// | `x <= y && x >= y` | `x === y` |
    /// | `x <= y && x !== y` | `x < y` |
    /// | `x >= y && x !== y` | `x > y` |
    ///
    /// The rule only checks comparisons of variables, properties, `this`, and literal values
    /// such as numbers and strings. It ignores comparisons that use `==` or `!=`, call a
    /// function, or use optional chaining (`?.`).
    ///
    /// The fix is unsafe because the combined comparison can give a different result when the
    /// two values are of different types, or when a value is `undefined` or `NaN`. For example,
    /// `undefined === undefined || undefined < undefined` is `true`, but
    /// `undefined <= undefined` is `false`. With `x = "5"`, `x === 5 || x < 5` is `false`, but
    /// `x <= 5` is `true`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// x === y || x < y;
    /// ```
    ///
    /// ```js
    /// x <= y && x >= y;
    /// ```
    ///
    /// ```js
    /// x <= y && x !== y;
    /// ```
    ///
    /// ```js
    /// x === y || y < x;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// x <= y;
    /// x >= y;
    /// x === y;
    /// x < y;
    /// x <= y || x < y;
    /// x === y || x < z;
    /// ```
    NoDoubleComparison,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description =
        "Disallow two comparisons of the same values that can be combined into one.",
);

impl Rule for NoDoubleComparison {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noDoubleComparison", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noDoubleComparison", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

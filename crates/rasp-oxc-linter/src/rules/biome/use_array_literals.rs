use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseArrayLiterals(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow Array constructors.
    ///
    /// ### Why is this bad?
    ///
    /// Use of the Array constructor to construct a new array is generally discouraged in favor of array literal notation because of the single-argument pitfall and because the Array global may be redefined.
    /// The exception is when the Array constructor intentionally creates sparse arrays of a specified size by giving the constructor a single numeric argument.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const xs = Array();
    /// ```
    ///
    /// ```js
    /// const xs = Array(0, 1, 2);
    /// ```
    ///
    /// ```js
    /// const xs = new Array(0, 1, 2);
    /// ```
    ///
    /// ```js
    /// const xs = Array(...args);
    /// ```
    ///
    /// ```ts
    /// const xs = new Array<number>()
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// const xs = Array(65000);
    /// ```
    ///
    /// ```js
    /// const xs = [0, 1, 2];
    /// ```
    UseArrayLiterals,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow Array constructors.",
);

impl Rule for UseArrayLiterals {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useArrayLiterals", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useArrayLiterals", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

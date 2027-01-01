use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoProcessGlobal(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow the use of `process` global.
    ///
    /// ### Why is this bad?
    ///
    /// Node.js and Deno expose `process` global but they are hard to statically analyze by tools,
    /// so code should not assume they are available. Instead, `import process from "node:process"`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const foo = process.env.FOO;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// import process from "node:process";
    ///
    /// const foo = process.env.FOO;
    /// ```
    ///
    /// The rule is not able to detect cases where the global object is aliased:
    ///
    /// ```js
    /// const foo = globalThis;
    /// const bar = foo.process;
    /// ```
    NoProcessGlobal,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow the use of `process` global.",
);

impl Rule for NoProcessGlobal {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noProcessGlobal", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noProcessGlobal", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

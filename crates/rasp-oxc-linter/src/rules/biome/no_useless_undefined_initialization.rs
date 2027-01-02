use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUselessUndefinedInitialization(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow initializing variables to `undefined`.
    ///
    /// ### Why is this bad?
    ///
    /// A variable that is declared and not initialized to any value automatically gets the value of `undefined`.
    /// It’s considered a best practice to avoid initializing variables to `undefined`.
    ///
    /// Please note that any inline comments attached to the initialization value or variable will be moved at the end of the variable declaration on auto-fix.
    /// Please be also aware that this differs from Eslint's behaviour.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// var a = undefined;
    /// ```
    /// ```js
    /// let b = undefined, c = 1, d = 2;
    /// ```
    /// ```js
    /// for (let i = 0; i < 100; i++) {
    /// 	let i = undefined;
    /// }
    /// ```
    /// ```js
    /// let f = /**/undefined/**/ ;
    /// ```
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// var a = 1;
    /// ```
    /// ```js
    /// class Foo {
    /// 	bar = undefined;
    /// }
    /// ```
    ///
    /// Exported variables are not flagged because in some frameworks (e.g., Svelte 4),
    /// initializing exported variables to `undefined` is used to declare optional props.
    ///
    /// ```js
    /// export let x = undefined;
    /// ```
    /// ```js
    /// let y = undefined;
    /// export { y };
    /// ```
    NoUselessUndefinedInitialization,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow initializing variables to `undefined`.",
);

impl Rule for NoUselessUndefinedInitialization {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUselessUndefinedInitialization", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUselessUndefinedInitialization", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

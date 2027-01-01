use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUselessContinue(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Avoid using unnecessary `continue`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    /// ```js
    /// loop: for (let i = 0; i < 5; i++) {
    ///   continue loop;
    /// }
    /// ```
    /// ```js
    /// while (i--) {
    ///   continue;
    /// }
    /// ```
    /// ```js
    /// while (1) {
    ///   continue;
    /// }
    /// ```
    /// ```js
    /// for (let i = 0; i < 10; i++) {
    ///   if (i > 5) {
    ///     console.log("foo");
    ///     continue;
    ///   } else if (i >= 5 && i < 8) {
    ///     console.log("test");
    ///   } else {
    ///     console.log("test");
    ///   }
    /// }
    /// ```
    /// ```js
    /// for (let i = 0; i < 9; i++) {
    ///   continue;
    /// }
    /// ```
    ///
    /// ```js
    /// test2: do {
    /// 	continue test2;
    /// } while (true);
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    /// ```js
    /// while (i) {
    ///   if (i > 5) {
    ///     continue;
    ///   }
    ///   console.log(i);
    ///   i--;
    /// }
    ///
    /// loop: while (1) {
    ///   forLoop: for (let i = 0; i < 5; i++) {
    ///     if (someCondition) {
    ///       continue loop;
    ///     }
    ///   }
    /// }
    /// ```
    NoUselessContinue,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Avoid using unnecessary `continue`.",
);

impl Rule for NoUselessContinue {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUselessContinue", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUselessContinue", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoSuspiciousSemicolonInJsx(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// It detects possible "wrong" semicolons inside JSX elements.
    ///
    /// ### Why is this bad?
    ///
    /// Semicolons that appear after a self-closing element or a closing element are usually the result of a typo of a refactor gone wrong.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// const Component = () => {
    ///   return (
    ///     <div>
    ///       <div />;
    ///     </div>
    ///  );
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// const Component = () => {
    ///   return (
    ///     <div>
    ///       <div />
    ///       ;
    ///     </div>
    ///   );
    /// }
    /// const Component2 = () => {
    ///   return (
    ///     <div>
    ///       <span>;</span>
    ///     </div>
    ///   );
    /// }
    /// ```
    NoSuspiciousSemicolonInJsx,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "It detects possible 'wrong' semicolons inside JSX elements.",
);

impl Rule for NoSuspiciousSemicolonInJsx {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noSuspiciousSemicolonInJsx", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noSuspiciousSemicolonInJsx", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

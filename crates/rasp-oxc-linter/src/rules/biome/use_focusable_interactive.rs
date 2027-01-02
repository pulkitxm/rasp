use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseFocusableInteractive(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Elements with an interactive role and interaction handlers must be focusable.
    ///
    /// ### Why is this bad?
    ///
    /// HTML elements with interactive roles must have `tabIndex` defined to ensure they are
    /// focusable. Without tabIndex, assistive technologies may not recognize these elements as
    /// interactive.
    /// You could also consider switching from an interactive role to its semantic HTML element
    /// instead.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <div role="button" />
    /// ```
    ///
    /// ```jsx
    /// <div role="tab" />
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <div role="button" tabIndex={0} />
    /// ```
    ///
    /// ```jsx
    /// <div />
    /// ```
    UseFocusableInteractive,
    biome,
    nursery,
    version = "0.2.0",
    short_description =
        "Elements with an interactive role and interaction handlers must be focusable.",
);

impl Rule for UseFocusableInteractive {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useFocusableInteractive", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useFocusableInteractive", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseSemanticElements(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforces using semantic DOM elements over the ARIA `role` property.
    ///
    /// ### Why is this bad?
    ///
    /// The `role` attribute is used to define the purpose of an element, but it should be used as a last resort.
    /// Using semantic elements like `<button>`, `<nav>` and others are more accessible and provide better semantics.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <div role="checkbox"></div>
    /// ```
    ///
    /// ```jsx
    /// <div role="separator"></div>
    /// ```
    ///
    /// ```jsx
    /// <div role="checkbox" />
    /// ```
    ///
    /// ```jsx
    /// <div role="separator" />
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <>
    ///   <input type="checkbox">label</input>
    ///   <hr/>
    ///   <div role="status"></div>
    /// </>;
    /// ```
    ///
    /// All elements with `role="img"` are ignored:
    ///
    /// ```jsx
    /// <div role="img" aria-label="That cat is so cute">
    ///   <p>&#x1F408; &#x1F602;</p>
    /// </div>
    /// ```
    ///
    /// Semantic elements with a matching role are not flagged (see [noRedundantRoles](https://biomejs.dev/linter/rules/no-redundant-roles/)):
    ///
    /// ```jsx
    /// <>
    ///   <nav role="navigation"></nav>
    ///   <footer role="contentinfo"></footer>
    /// </>;
    /// ```
    UseSemanticElements,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Enforces using semantic DOM elements over the ARIA `role` property.",
);

impl Rule for UseSemanticElements {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useSemanticElements", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useSemanticElements", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

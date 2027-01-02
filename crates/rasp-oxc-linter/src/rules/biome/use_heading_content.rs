use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseHeadingContent(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce that heading elements (h1, h2, etc.) have content and that the content is accessible to screen readers. Accessible means that it is not hidden using the aria-hidden prop.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <h1 />
    /// ```
    ///
    /// ```jsx
    /// <h1><div aria-hidden /></h1>
    /// ```
    ///
    /// ```jsx
    /// <h1 aria-label="Screen reader content" aria-hidden>invisible content</h1>
    /// ```
    ///
    /// ```jsx
    /// <h1></h1>
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <h1>heading</h1>
    /// ```
    ///
    /// ```jsx
    /// <h1><div aria-hidden="true"></div>visible content</h1>
    /// ```
    ///
    /// ```jsx
    /// <h1 aria-label="Screen reader content"><div aria-hidden="true">invisible content</div></h1>
    /// ```
    ///
    /// ```jsx
    /// <h1 dangerouslySetInnerHTML={{ __html: "heading" }} />
    /// ```
    ///
    /// ```jsx
    /// <h1><div aria-hidden />visible content</h1>
    /// ```
    ///
    /// ### Accessibility guidelines
    ///
    /// - [WCAG 2.4.6](https://www.w3.org/TR/UNDERSTANDING-WCAG20/navigation-mechanisms-descriptive.html)
    UseHeadingContent,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Enforce that heading elements (h1, h2, etc.) have content and that the content is accessible to screen readers. Accessible means that it is not hidden using the aria-hidden prop.",
);

impl Rule for UseHeadingContent {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useHeadingContent", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useHeadingContent", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

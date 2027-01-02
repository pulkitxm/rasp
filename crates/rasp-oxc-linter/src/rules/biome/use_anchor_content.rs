use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseAnchorContent(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce that anchors have content and that the content is accessible to screen readers.
    ///
    /// ### Why is this bad?
    ///
    /// Accessible means the content is not hidden using the `aria-hidden` attribute.
    /// Anchor tags should have text content that describes the link destination for screen reader users.
    /// An `aria-label`, `aria-labelledby`, or `title` attribute alone doesn't satisfy this rule.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <a />
    /// ```
    ///
    /// ```jsx
    /// <a></a>
    /// ```
    ///
    /// ```jsx
    /// <a>    </a>
    /// ```
    ///
    /// ```jsx
    /// <a aria-hidden>content</a>
    /// ```
    ///
    /// ```jsx
    /// <a><span aria-hidden="true">content</span></a>
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <a>content</a>
    /// ```
    ///
    /// ```jsx
    /// function html() {
    ///     return { __html: "foo" }
    /// }
    /// <a dangerouslySetInnerHTML={html()} />
    /// ```
    ///
    /// ```jsx
    /// <a><TextWrapper aria-hidden={true} />content</a>
    /// ```
    ///
    /// ```jsx
    /// <a><div aria-hidden="true"></div>content</a>
    /// ```
    ///
    /// The following is valid because `<a>` is used as a JSX attribute value on a custom
    /// component. The rule is suppressed for any such prop on a custom component, as the
    /// component may render the anchor as a content wrapper whose children supply the link text.
    ///
    /// ```jsx
    /// <Button render={<a href="/home" aria-label="Home" />}>Home</Button>
    /// ```
    ///
    /// ### Accessibility guidelines
    ///
    /// - [WCAG 2.4.4](https://www.w3.org/WAI/WCAG21/Understanding/link-purpose-in-context)
    /// - [WCAG 4.1.2](https://www.w3.org/WAI/WCAG21/Understanding/name-role-value)
    UseAnchorContent,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description =
        "Enforce that anchors have content and that the content is accessible to screen readers.",
);

impl Rule for UseAnchorContent {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useAnchorContent", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useAnchorContent", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

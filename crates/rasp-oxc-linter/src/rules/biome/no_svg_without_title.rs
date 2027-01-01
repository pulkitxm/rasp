use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoSvgWithoutTitle(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforces the usage of the `title` element for the `svg` element.
    ///
    /// ### Why is this bad?
    ///
    /// It is not possible to specify the `alt` attribute for the `svg` as for the `img`.
    /// To make svg accessible, the following methods are available:
    /// - provide the `title` element as the first child to `svg`
    /// - provide `role="img"` and `aria-label` or `aria-labelledby` to `svg`
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <svg>foo</svg>
    /// ```
    ///
    /// ```jsx
    /// <svg>
    ///     <title></title>
    ///     <circle />
    /// </svg>
    /// ```
    ///
    /// ```jsx
    /// <svg>foo</svg>
    /// ```
    ///
    /// ```jsx
    /// <svg>
    ///     <rect />
    ///     <rect />
    ///     <g>
    ///         <title>foo</title>
    ///         <circle />
    ///         <circle />
    ///     </g>
    /// </svg>
    /// ```
    ///
    /// ```jsx
    /// <svg role="graphics-symbol"><rect /></svg>
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <svg>
    ///     <title>Pass</title>
    ///     <circle />
    /// </svg>
    /// ```
    ///
    /// ```jsx
    /// <svg role="img" aria-labelledby="title">
    ///     <span id="title">Pass</span>
    /// </svg>
    /// ```
    ///
    /// ```jsx
    /// <svg role="img" aria-label="title">
    ///     <span id="title">Pass</span>
    /// </svg>
    /// ```
    ///
    /// ```jsx
    /// <svg role="graphics-symbol">
    ///     <title>Pass</title>
    ///     <rect />
    /// </svg>
    /// ```
    ///
    /// ```jsx
    /// <svg aria-hidden="true"><rect /></svg>
    /// ```
    ///
    /// ```jsx
    /// <svg aria-hidden><rect /></svg>
    /// ```
    ///
    /// ```jsx
    /// <svg role="img" aria-label="">
    ///     <span id="">Pass</span>
    /// </svg>
    /// ```
    ///
    /// ```jsx
    /// <svg role="presentation">foo</svg>
    /// ```
    ///
    /// ### Accessibility guidelines
    /// [Document Structure – SVG 1.1 (Second Edition)](https://www.w3.org/TR/SVG11/struct.html#DescriptionAndTitleElements)
    /// [ARIA: img role - Accessibility | MDN](https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Roles/img_role)
    /// [Accessible SVGs | CSS-Tricks - CSS-Tricks](https://css-tricks.com/accessible-svgs/)
    /// [Contextually Marking up accessible images and SVGs | scottohara.me](https://www.scottohara.me/blog/2019/05/22/contextual-images-svgs-and-a11y.html)
    /// [Accessible SVGs](https://www.unimelb.edu.au/accessibility/techniques/accessible-svgs)
    NoSvgWithoutTitle,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Enforces the usage of the `title` element for the `svg` element.",
);

impl Rule for NoSvgWithoutTitle {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noSvgWithoutTitle", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noSvgWithoutTitle", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}

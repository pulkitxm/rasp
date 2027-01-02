use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_css_syntax::{AnyCssQueryFeature, CssMediaQueryList, CssSyntaxToken};
use biome_diagnostics::Severity;
use biome_rowan::AstNode;
use biome_rule_options::no_unknown_media_feature_name::NoUnknownMediaFeatureNameOptions;

use crate::css::utils::is_media_feature_name;

declare_lint_rule! {
    /// Disallow unrecognized feature names in media queries.
    ///
    /// Media features describe conditions such as viewport width, display resolution, or user
    /// preferences. The rule recognizes names from CSS specifications, including editor drafts,
    /// and validates vendor-prefixed names.
    ///
    /// See [MDN's media-query reference](https://developer.mozilla.org/en-US/docs/Web/CSS/@media)
    /// and the W3C specifications for [Media Queries Level 4](https://www.w3.org/TR/mediaqueries-4/)
    /// and [Level 5](https://www.w3.org/TR/mediaqueries-5/).
    ///
    /// ## SCSS limitations
    ///
    /// Media feature names containing SCSS interpolation are ignored because the emitted name cannot
    /// be determined statically.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// @media screen and (unknown > 320px) {}
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// @media only screen and (min-width: 320px) and (max-width: 480px) and (unknown: 150dpi) {}
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// @media (not(unknown < 320px)) and (max-width > 640px) {}
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// @media (400px <= unknown <= 700px) {}
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// @media screen and (width > 320px) {}
    /// ```
    ///
    /// ```css
    /// @media only screen and (min-width: 320px) and (max-width: 480px) and (resolution: 150dpi) {}
    /// ```
    ///
    /// ```css
    /// @media (not(min-width < 320px)) and (max-width > 640px) {}
    /// ```
    ///
    /// ```css
    /// @media (400px <= width <= 700px) {}
    /// ```
    ///
    /// ```css
    /// @media screen and (-webkit-width > 320px) {}
    /// ```
    ///
    /// ```css
    /// @custom-media --mobile (max-width: 768px);
    /// @media screen and (--mobile) {}
    /// ```
    ///
    pub NoUnknownMediaFeatureName {
        version: "1.8.0",
        name: "noUnknownMediaFeatureName",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("media-feature-name-no-unknown").same()],
    }
}

impl Rule for NoUnknownMediaFeatureName {
    type Query = Ast<CssMediaQueryList>;
    type State = CssSyntaxToken;
    type Signals = Box<[Self::State]>;
    type Options = NoUnknownMediaFeatureNameOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        ctx.query()
            .syntax()
            .descendants()
            .filter_map(AnyCssQueryFeature::cast)
            .filter_map(feature_name)
            .filter(|name| !is_media_feature_name(name.text_trimmed()))
            .collect()
    }

    fn diagnostic(_: &RuleContext<Self>, name: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                name.text_trimmed_range(),
                markup! {
                    "Unexpected unknown media feature name "<Emphasis>{name.text_trimmed()}</Emphasis>"."
                },
            )
            .note(markup! {
                "Browsers treat a media query that contains an unknown feature as not matching. Another query in a comma-separated list can still match."
            })
            .note(markup! {
                "You should use media feature names defined in the CSS Specifications."
            }),
        )
    }
}

/// The name that a media feature is about. A name from a custom property or a function cannot be
/// judged.
fn feature_name(feature: AnyCssQueryFeature) -> Option<CssSyntaxToken> {
    let name = match feature {
        AnyCssQueryFeature::CssQueryFeaturePlain(feature) => feature.name(),
        AnyCssQueryFeature::CssQueryFeatureRange(feature) => feature.left(),
        AnyCssQueryFeature::CssQueryFeatureReverseRange(feature) => feature.right(),
        AnyCssQueryFeature::CssQueryFeatureRangeInterval(feature) => feature.name(),
        AnyCssQueryFeature::CssQueryFeatureBoolean(feature) => feature.name(),
    };
    name.ok()?.as_css_identifier()?.value_token().ok()
}

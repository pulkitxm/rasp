#[cfg(feature = "js")]
mod biome;

#[cfg(feature = "js")]
use biome::{css, html, json, styles};

use super::{FileCtx, Options};
use crate::diagnostic::Finding;
use crate::lang::Lang;

pub(crate) type Wanted = (&'static str, &'static str);
type Found = Vec<(&'static str, Outcome, Finding)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Problem,
    Unchecked,
}

pub(crate) struct Language {
    pub(crate) name: &'static str,
    pub(crate) rules: &'static [Wanted],
    pub(crate) check: fn(&FileCtx<'_>, &[Wanted], &Options) -> Found,
}

pub(crate) const LANGUAGES: [Language; 3] = [
    Language {
        name: "css",
        rules: CSS,
        check: css,
    },
    Language {
        name: "html",
        rules: HTML,
        check: html,
    },
    Language {
        name: "json",
        rules: JSON,
        check: json,
    },
];

static STYLES_OF_HTML: Language = Language {
    name: "html",
    rules: CSS,
    check: styles,
};

pub(crate) fn of(lang: Lang, path: &str) -> impl Iterator<Item = &'static Language> {
    let extension = path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let extension = extension.as_deref();
    let name = match lang {
        Lang::Css => Some("css"),
        Lang::Html if matches!(extension, Some("html" | "htm")) => Some("html"),
        Lang::Json if !matches!(extension, Some("jsonl" | "geojson")) => Some("json"),
        Lang::Jsonc if extension != Some("json5") => Some("json"),
        _ => None,
    };
    LANGUAGES
        .iter()
        .chain([&STYLES_OF_HTML])
        .filter(move |language| name == Some(language.name))
}

pub(crate) fn rules() -> impl Iterator<Item = &'static Wanted> {
    LANGUAGES.iter().flat_map(|language| language.rules)
}

const CSS: &[Wanted] = &[
    ("css-baseline", "useBaseline"),
    ("css-deprecated-media-type", "noDeprecatedMediaType"),
    ("css-descending-specificity", "noDescendingSpecificity"),
    ("css-duplicate-at-import-rules", "noDuplicateAtImportRules"),
    (
        "css-duplicate-custom-properties",
        "noDuplicateCustomProperties",
    ),
    ("css-duplicate-font-names", "noDuplicateFontNames"),
    ("css-duplicate-properties", "noDuplicateProperties"),
    ("css-duplicate-selectors", "noDuplicateSelectors"),
    (
        "css-duplicate-selectors-keyframe-block",
        "noDuplicateSelectorsKeyframeBlock",
    ),
    ("css-empty-block", "noEmptyBlock"),
    ("css-empty-source", "noEmptySource"),
    (
        "css-excessive-selector-classes",
        "noExcessiveSelectorClasses",
    ),
    ("css-generic-font-names", "useGenericFontNames"),
    ("css-important-in-keyframe", "noImportantInKeyframe"),
    ("css-important-styles", "noImportantStyles"),
    (
        "css-invalid-direction-in-linear-gradient",
        "noInvalidDirectionInLinearGradient",
    ),
    ("css-invalid-grid-areas", "noInvalidGridAreas"),
    (
        "css-invalid-position-at-import-rule",
        "noInvalidPositionAtImportRule",
    ),
    ("css-irregular-whitespace", "noIrregularWhitespace"),
    ("css-missing-var-function", "noMissingVarFunction"),
    (
        "css-shorthand-property-overrides",
        "noShorthandPropertyOverrides",
    ),
    ("css-unknown-at-rules", "noUnknownAtRules"),
    ("css-unknown-function", "noUnknownFunction"),
    (
        "css-unknown-media-feature-name",
        "noUnknownMediaFeatureName",
    ),
    ("css-unknown-property", "noUnknownProperty"),
    ("css-unknown-pseudo-class", "noUnknownPseudoClass"),
    ("css-unknown-pseudo-element", "noUnknownPseudoElement"),
    ("css-unknown-type-selector", "noUnknownTypeSelector"),
    ("css-unknown-unit", "noUnknownUnit"),
    ("css-unmatchable-anb-selector", "noUnmatchableAnbSelector"),
    ("css-useless-escape-in-string", "noUselessEscapeInString"),
];

const HTML: &[Wanted] = &[
    ("html-access-key", "noAccessKey"),
    ("html-alt-text", "useAltText"),
    ("html-ambiguous-anchor-text", "noAmbiguousAnchorText"),
    ("html-anchor-content", "useAnchorContent"),
    (
        "html-aria-activedescendant-with-tabindex",
        "useAriaActivedescendantWithTabindex",
    ),
    ("html-aria-hidden-on-focusable", "noAriaHiddenOnFocusable"),
    ("html-aria-props-for-role", "useAriaPropsForRole"),
    (
        "html-aria-props-supported-by-role",
        "useAriaPropsSupportedByRole",
    ),
    (
        "html-aria-unsupported-elements",
        "noAriaUnsupportedElements",
    ),
    ("html-autofocus", "noAutofocus"),
    ("html-button-type", "useButtonType"),
    ("html-distracting-elements", "noDistractingElements"),
    ("html-duplicate-attributes", "noDuplicateAttributes"),
    ("html-focusable-interactive", "useFocusableInteractive"),
    ("html-header-scope", "noHeaderScope"),
    ("html-heading-content", "useHeadingContent"),
    ("html-html-lang", "useHtmlLang"),
    ("html-iframe-sandbox", "useIframeSandbox"),
    ("html-iframe-title", "useIframeTitle"),
    (
        "html-interactive-element-to-noninteractive-role",
        "noInteractiveElementToNoninteractiveRole",
    ),
    ("html-key-with-click-events", "useKeyWithClickEvents"),
    ("html-key-with-mouse-events", "useKeyWithMouseEvents"),
    ("html-label-without-control", "noLabelWithoutControl"),
    ("html-media-caption", "useMediaCaption"),
    (
        "html-noninteractive-element-interactions",
        "noNoninteractiveElementInteractions",
    ),
    (
        "html-noninteractive-element-to-interactive-role",
        "noNoninteractiveElementToInteractiveRole",
    ),
    ("html-noninteractive-tabindex", "noNoninteractiveTabindex"),
    ("html-positive-tabindex", "noPositiveTabindex"),
    ("html-redundant-alt", "noRedundantAlt"),
    ("html-redundant-roles", "noRedundantRoles"),
    ("html-restricted-elements", "noRestrictedElements"),
    ("html-script-url", "noScriptUrl"),
    ("html-semantic-elements", "useSemanticElements"),
    (
        "html-static-element-interactions",
        "noStaticElementInteractions",
    ),
    ("html-svg-without-title", "noSvgWithoutTitle"),
    ("html-sync-scripts", "noSyncScripts"),
    ("html-valid-anchor", "useValidAnchor"),
    ("html-valid-aria-props", "useValidAriaProps"),
    ("html-valid-aria-role", "useValidAriaRole"),
    ("html-valid-aria-values", "useValidAriaValues"),
    ("html-valid-autocomplete", "useValidAutocomplete"),
    ("html-valid-lang", "useValidLang"),
];

const JSON: &[Wanted] = &[
    ("json-duplicate-dependencies", "noDuplicateDependencies"),
    ("json-empty-object-keys", "noEmptyObjectKeys"),
    ("json-required-scripts", "useRequiredScripts"),
    ("json-untrusted-licenses", "noUntrustedLicenses"),
];

#[cfg(not(feature = "js"))]
fn without(wanted: &[Wanted], language: &str) -> Found {
    let why = format!("this rasp was built without the rules for {language}");
    let first = wanted.first();
    first
        .map(|(id, _)| (*id, Outcome::Problem, Finding::new(0, 0, why)))
        .into_iter()
        .collect()
}

#[cfg(not(feature = "js"))]
fn css(_: &FileCtx<'_>, wanted: &[Wanted], _: &Options) -> Found {
    without(wanted, "CSS")
}

#[cfg(not(feature = "js"))]
fn html(_: &FileCtx<'_>, wanted: &[Wanted], _: &Options) -> Found {
    without(wanted, "HTML")
}

#[cfg(not(feature = "js"))]
fn json(_: &FileCtx<'_>, wanted: &[Wanted], _: &Options) -> Found {
    without(wanted, "JSON")
}

#[cfg(not(feature = "js"))]
fn styles(_: &FileCtx<'_>, wanted: &[Wanted], _: &Options) -> Found {
    without(wanted, "CSS")
}

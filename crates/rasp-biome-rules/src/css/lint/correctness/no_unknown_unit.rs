use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_css_syntax::CssIdentifier;
use biome_css_syntax::{
    AnyCssAttrUnit, AnyCssDimension, CssFunction, CssGenericProperty, CssQueryFeaturePlain,
    CssSyntaxKind, CssSyntaxNode, CssSyntaxToken,
};
use biome_diagnostics::Severity;
use biome_rowan::{AstNode, SyntaxNodeCast, TextRange, declare_node_union};
use biome_rule_options::no_unknown_unit::NoUnknownUnitOptions;
use biome_string_case::StrLikeExtension;

const RESOLUTION_MEDIA_FEATURE_NAMES: [&str; 3] =
    ["resolution", "min-resolution", "max-resolution"];

declare_lint_rule! {
    /// Disallow unrecognized CSS units.
    ///
    /// A unit follows a number and describes its measurement, as in `10px`, `2rem`, or `500ms`.
    /// See [MDN's value and unit guide](https://developer.mozilla.org/en-US/docs/Learn/CSS/Building_blocks/Values_and_units#lengths).
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// a {
    ///   width: 10pixels;
    /// }
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// a {
    ///   width: calc(10px + 10pixels);
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// a {
    ///   width: 10px;
    /// }
    /// ```
    ///
    /// ```css
    /// a {
    ///   width: 10Px;
    /// }
    /// ```
    ///
    /// ```css
    /// a {
    ///   width: 10pX;
    /// }
    /// ```
    ///
    /// ```css
    /// a {
    ///   width: calc(10px + 10px);
    /// }
    /// ```
    ///
    pub NoUnknownUnit {
        version: "1.8.0",
        name: "noUnknownUnit",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("unit-no-unknown").same()],
    }
}

declare_node_union! {
    pub AnyCssUnit  = AnyCssDimension | AnyCssAttrUnit
}

pub struct NoUnknownUnitState {
    unit: String,
    span: TextRange,
}

impl Rule for NoUnknownUnit {
    type Query = Ast<AnyCssUnit>;
    type State = NoUnknownUnitState;
    type Signals = Option<Self::State>;
    type Options = NoUnknownUnitOptions;

    fn run(ctx: &RuleContext<Self>) -> Option<Self::State> {
        let node = ctx.query();

        match node {
            AnyCssUnit::AnyCssDimension(dimension) => {
                match dimension {
                    AnyCssDimension::CssUnknownDimension(dimension) => {
                        let unit_token = dimension.unit_token().ok()?;
                        let unit = unit_token.text_trimmed().to_string();
                        if is_hack_for_internet_explorer(&unit) {
                            return None;
                        }

                        Some(NoUnknownUnitState {
                            unit,
                            span: unit_token.text_trimmed_range(),
                        })
                    }
                    AnyCssDimension::CssRegularDimension(dimension) => {
                        let unit_token = dimension.unit_token().ok()?;
                        let unit = unit_token.text_trimmed().to_string();

                        // The `x` unit is parsed as `CssRegularDimension`, but it is used for describing resolutions.
                        // This check is to disallow the use of the `x` unit outside this specific context.
                        if unit == "x" {
                            let allow_x = is_a_resolution(&unit_token)?;

                            if !allow_x {
                                return Some(NoUnknownUnitState {
                                    unit,
                                    span: unit_token.text_trimmed_range(),
                                });
                            }
                        }

                        None
                    }
                    _ => None,
                }
            }
            AnyCssUnit::AnyCssAttrUnit(unit) => match unit {
                AnyCssAttrUnit::CssUnknownAttrUnit(unit) => {
                    let unit_token = unit.unit_token().ok()?;
                    let unit = unit_token.text_trimmed().to_string();

                    Some(NoUnknownUnitState {
                        unit,
                        span: unit_token.text_trimmed_range(),
                    })
                }
                _ => None,
            },
        }
    }

    fn diagnostic(_: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state.span,
                markup! {
                    "Unexpected unknown unit: "<Emphasis>{ state.unit }</Emphasis>
                },
            )
            .note(markup! {
                "See "<Hyperlink href="https://developer.mozilla.org/en-US/docs/Learn/CSS/Building_blocks/Values_and_units#lengths">"MDN web docs"</Hyperlink>" for more details."
            })
            .note(markup! {
                "Browsers ignore a declaration that contains an unknown unit, so the value is not applied."
            })
            .footer_list(
                markup! {
                    "Use a known unit instead, such as:"
                },
                ["px", "em", "rem", "etc."],
            ),

        )
    }
}

/// Tells whether a unit ends with the `\9` or `\0` that only old releases of Internet Explorer
/// read, as in `width: 20px\9`.
fn is_hack_for_internet_explorer(unit: &str) -> bool {
    let Some((unit, end)) = unit.split_once('\\') else {
        return false;
    };
    let is_known = unit.is_empty() || KNOWN_UNITS.contains(&unit.to_ascii_lowercase().as_str());
    is_known && matches!(end, "0" | "9" | "0/")
}

const KNOWN_UNITS: [&str; 15] = [
    "ch", "cm", "deg", "em", "ex", "in", "mm", "ms", "pc", "pt", "px", "rem", "s", "vh", "vw",
];

fn is_a_resolution(unit: &CssSyntaxToken) -> Option<bool> {
    for ancestor in unit.ancestors().skip(1) {
        if allows_x(ancestor)? {
            return Some(true);
        }
    }
    Some(false)
}

fn allows_x(ancestor: CssSyntaxNode) -> Option<bool> {
    match ancestor.kind() {
        CssSyntaxKind::CSS_FUNCTION => {
            let function = ancestor.cast::<CssFunction>()?.name().ok()?;
            let name = function.as_css_identifier()?.value_token().ok()?;
            let name = name.text_trimmed().to_ascii_lowercase_cow();
            Some(name.ends_with("image-set"))
        }
        CssSyntaxKind::CSS_GENERIC_PROPERTY => {
            let property = ancestor.cast::<CssGenericProperty>()?.name().ok()?;
            let name = property.as_css_identifier()?.value_token().ok()?;
            Some(name.text_trimmed().to_ascii_lowercase_cow() == "image-resolution")
        }
        CssSyntaxKind::CSS_QUERY_FEATURE_PLAIN => {
            let feature = ancestor.cast::<CssQueryFeaturePlain>()?.name().ok()?;
            let name = feature.as_css_identifier();
            let name = name.and_then(|name| name.value_token().ok());
            Some(name.is_some_and(|name| {
                let name = name.text_trimmed().to_ascii_lowercase_cow();
                RESOLUTION_MEDIA_FEATURE_NAMES.contains(&name.as_ref())
            }))
        }
        CssSyntaxKind::CSS_QUERY_FEATURE_RANGE
        | CssSyntaxKind::CSS_QUERY_FEATURE_REVERSE_RANGE
        | CssSyntaxKind::CSS_QUERY_FEATURE_RANGE_INTERVAL => {
            let names = ancestor.descendants().filter_map(CssIdentifier::cast);
            Some(
                names
                    .filter_map(|name| name.value_token().ok())
                    .any(|name| {
                        let name = name.text_trimmed().to_ascii_lowercase_cow();
                        RESOLUTION_MEDIA_FEATURE_NAMES.contains(&name.as_ref())
                    }),
            )
        }
        _ => Some(false),
    }
}

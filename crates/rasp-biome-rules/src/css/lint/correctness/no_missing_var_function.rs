use crate::css::utils::vender_prefix;
use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_css_syntax::CssFunction;
use biome_css_syntax::{
    AnyCssProperty, CssDashedIdentifier, CssDeclaration, CssGenericProperty, CssIfBranch,
    CssSyntaxKind,
};
use biome_diagnostics::Severity;
use biome_rowan::{AstNode, Text};
use biome_rule_options::no_missing_var_function::NoMissingVarFunctionOptions;
use biome_string_case::StrLikeExtension;

use crate::css::services::semantic::Semantic;

declare_lint_rule! {
    /// Require `var()` when using a declared CSS custom property.
    ///
    /// Custom property names begin with `--`, but their values must be read with `var(--name)`.
    /// Writing the name directly does not substitute the custom property's value.
    ///
    /// The rule has the following limits:
    ///
    /// - It reports only custom properties that are declared and visible in the same source.
    /// - It skips properties where a name beginning with `--` can be an ordinary value.
    /// - It skips the following properties:
    ///   - `animation`
    ///   - `animation-name`
    ///   - `container-name`
    ///   - `counter-increment`
    ///   - `counter-reset`
    ///   - `counter-set`
    ///   - `grid-column`
    ///   - `grid-column-end`
    ///   - `grid-column-start`
    ///   - `grid-row`
    ///   - `grid-row-end`
    ///   - `grid-row-start`
    ///   - `list-style`
    ///   - `list-style-type`
    ///   - `transition`
    ///   - `transition-property`
    ///   - `view-transition-name`
    ///   - `will-change`
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// a {
    ///   --foo: red;
    ///   color: --foo;
    /// }
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// .parent {
    ///   --foo: red;
    ///   .child {
    ///     color: --foo;
    ///   }
    /// }
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// @property --bar {}
    ///
    /// a {
    ///   color: --bar;
    /// }
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// :root {
    ///   --baz: 0;
    /// }
    ///
    /// a {
    ///   --foo: --baz;
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// p {
    ///   color: var(--foo);
    /// }
    /// ```
    ///
    /// ```css
    /// p {
    ///   --foo: red;
    ///   color: var(--foo);
    /// }
    /// ```
    ///
    /// An undeclared name is not reported because the rule cannot determine whether it was meant
    /// to refer to a custom property:
    ///
    /// ```css
    /// p {
    ///   color: --foo;
    /// }
    /// ```
    ///
    /// ```css
    /// *:root {
    /// --global: red;
    /// }
    ///
    /// a {
    ///     color: var(--global);
    /// }
    /// ```
    ///
    /// ```css
    /// @property --global-value {}
    /// a {
    ///   color: var(--global-value);
    /// }
    /// ```
    ///
    /// ```css
    /// a {
    ///   view-transition-name: --bbb;
    /// }
    /// ```
    ///
    pub NoMissingVarFunction {
        version: "1.9.2",
        name: "noMissingVarFunction",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("custom-property-no-missing-var-function").same()],
    }
}

/// Properties whose value can be a name of its own that starts with two dashes.
pub const IGNORED_PROPERTIES: [&str; 44] = [
    "anchor-name",
    "anchor-scope",
    "animation",
    "animation-name",
    "animation-range",
    "animation-timeline",
    "animation-trigger",
    "container",
    "container-name",
    "counter-increment",
    "counter-reset",
    "counter-set",
    "font-palette",
    "grid-area",
    "grid-column",
    "grid-column-end",
    "grid-column-start",
    "grid-row",
    "grid-row-end",
    "grid-row-start",
    "grid-template",
    "grid-template-areas",
    "grid-template-columns",
    "grid-template-rows",
    "list-style",
    "list-style-type",
    "page",
    "position-anchor",
    "position-area",
    "position-try",
    "position-try-fallbacks",
    "scroll-timeline",
    "scroll-timeline-name",
    "timeline-scope",
    "timeline-trigger",
    "timeline-trigger-name",
    "transition",
    "transition-property",
    "view-timeline",
    "view-timeline-name",
    "view-transition-class",
    "view-transition-group",
    "view-transition-name",
    "will-change",
];

impl Rule for NoMissingVarFunction {
    type Query = Semantic<CssDashedIdentifier>;
    type State = CssDashedIdentifier;
    type Signals = Option<Self::State>;
    type Options = NoMissingVarFunctionOptions;

    fn run(ctx: &RuleContext<Self>) -> Option<Self::State> {
        let node = ctx.query();
        if is_wrapped_in_var(node) {
            return None;
        }

        let property_name = get_property_name(node)?;
        let custom_variable_name = node.to_trimmed_text();

        let property_name = property_name.to_ascii_lowercase_cow();
        let bare_name = property_name
            .strip_prefix(vender_prefix(&property_name))
            .unwrap_or(&property_name);
        if IGNORED_PROPERTIES.contains(&bare_name)
            || property_name.starts_with("--") && !is_whole_value(node)
        {
            return None;
        }

        let model = ctx.model();
        let is_declared =
            model
                .get_ancestor_declarations_by_range(node.range())
                .any(|declaration| {
                    declaration
                        .property()
                        .value()
                        .is_ok_and(|value| value.text() == custom_variable_name.text())
                });

        if is_declared
            || model
                .global_custom_variables()
                .contains_key(custom_variable_name.text())
        {
            return Some(node.clone());
        }

        None
    }

    fn diagnostic(_: &RuleContext<Self>, node: &Self::State) -> Option<RuleDiagnostic> {
        let span = node.range();
        let custom_variable_name = node.to_trimmed_text();
        let custom_variable_name = custom_variable_name.text();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                span,
                markup! {
                    "CSS variables '"<Emphasis>{custom_variable_name}</Emphasis>"' is used without the 'var()' function"
                },
            )
            .note(markup! {
                    "CSS variables should be used with the 'var()' function to ensure proper fallback behavior and browser compatibility."
            })
            .note(markup! {
                    "Wrap the variable in 'var()', for example "<Emphasis>"var("{custom_variable_name}")"</Emphasis>"."
            }),
        )
    }
}

fn is_wrapped_in_var(node: &CssDashedIdentifier) -> bool {
    let mut current_node = node.syntax().parent();
    while let Some(parent) = current_node {
        match parent.kind() {
            // Ignore declarations of custom properties
            // e.g. `--custom-property: {}`
            CssSyntaxKind::CSS_GENERIC_PROPERTY => {
                let Some(property) = CssGenericProperty::cast(parent) else {
                    return false;
                };
                return property
                    .name()
                    .is_ok_and(|name| name.range() == node.range());
            }
            // e.g `color: --custom-property;`
            //             ^^^^^^^^^^^^^^^^ CSS_GENERIC_COMPONENT_VALUE_LIST
            CssSyntaxKind::CSS_GENERIC_COMPONENT_VALUE_LIST => return false,
            CssSyntaxKind::CSS_FUNCTION => {
                let name = CssFunction::cast(parent)
                    .and_then(|function| function.name().ok())
                    .map(|name| name.to_trimmed_string().to_ascii_lowercase())
                    .unwrap_or_default();
                return takes_a_name(&name);
            }
            CssSyntaxKind::CSS_IF_BRANCH
                if CssIfBranch::cast_ref(&parent)
                    .and_then(|branch| branch.value().ok())
                    .is_some_and(|value| value.range().contains_range(node.range())) =>
            {
                return false;
            }
            CssSyntaxKind::SCSS_LEGACY_IF_FUNCTION => return false,
            _ => {}
        }
        current_node = parent.parent();
    }
    false
}

/// Tells whether a function takes the name of a custom property. That is so for a function of a
/// tool, such as `theme(--color-shop)` of Tailwind, and for one that the page defines itself.
fn takes_a_name(function: &str) -> bool {
    matches!(
        function,
        "var" | "theme" | "style" | "attr" | "anchor" | "anchor-size" | "inherit" | "ident"
    ) || function.starts_with("--")
}

/// A custom property can hold a list for `transition`, so a name beside other words is no mistake.
fn is_whole_value(node: &CssDashedIdentifier) -> bool {
    node.syntax()
        .ancestors()
        .find_map(CssGenericProperty::cast)
        .and_then(|property| property.value().ok())
        .is_some_and(|value| value.range() == node.range())
}

fn get_property_name(node: &CssDashedIdentifier) -> Option<Text> {
    let mut current_node = node.syntax().parent();
    while let Some(parent) = current_node {
        if let Some(node) = CssDeclaration::cast(parent.clone()) {
            let prop = node.property().ok()?;
            return match prop {
                AnyCssProperty::CssBogusProperty(_) => None,
                AnyCssProperty::CssComposesProperty(prop) => {
                    Some(prop.name().ok()?.to_trimmed_text())
                }
                AnyCssProperty::CssGenericProperty(prop) => {
                    Some(prop.name().ok()?.to_trimmed_text())
                }
            };
        }
        current_node = parent.parent();
    }
    None
}

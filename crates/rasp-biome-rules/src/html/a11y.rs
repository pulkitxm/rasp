//! Shared accessibility helper functions for HTML lint rules.
//!
//! This module provides reusable utilities for checking accessibility-related
//! attributes and element states. All helpers follow a layered architecture:
//!
//! 1. **Core helpers** (private): Low-level attribute value extraction and checks
//! 2. **Element helpers** (public): Higher-level checks on HTML elements
//! 3. **Type-specific variants** (public): Optimized versions that avoid cloning

use biome_aria::event_handlers::matches_event_handler;
use biome_html_syntax::element_ext::AnyHtmlTagElement;
use biome_html_syntax::{AnyHtmlAttribute, AnyVueDirective};
use biome_rowan::{AstNode as _, AstNodeList};

// ============================================================================
// Core attribute value helpers (private)
// ============================================================================

/// Checks if an `aria-hidden` attribute has a truthy value.
///
/// Per ARIA spec, `aria-hidden` accepts only `"true"` or `"false"` as valid values.
/// Returns `true` only for non-empty values that are not `"false"` (case-insensitive).
/// Missing values, empty strings, and whitespace-only values are considered falsy.
///
/// Ref: <https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Reference/Attributes/aria-hidden>
fn is_aria_hidden_value_truthy(attribute: &AnyHtmlAttribute) -> bool {
    attribute.as_static_value().is_some_and(|value| {
        let trimmed = value.text().trim();
        !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("false")
    })
}

/// Checks if an attribute value equals `"true"` exactly (case-sensitive).
fn is_strict_true_value(attribute: &AnyHtmlAttribute) -> bool {
    attribute
        .as_static_value()
        .is_some_and(|value| value.text() == "true")
}

/// Checks if an attribute has a non-empty value after trimming whitespace.
///
/// Returns `false` for attributes with no value, empty strings, or whitespace-only values.
fn has_non_empty_value(attribute: &AnyHtmlAttribute) -> bool {
    match attribute {
        AnyHtmlAttribute::HtmlAttribute(html_attribute) => {
            if html_attribute.initializer().is_none() {
                return false;
            }
            if let Some(static_value) = html_attribute.as_static_value()
                && let Some(static_value) = static_value.as_string_constant()
            {
                return !static_value.trim().is_empty();
            }
            true
        }
        // Vue directives always have a bound expression, so always non-empty
        _ => true,
    }
}

/// Checks if an attribute value matches the expected string (case-insensitive).
///
/// Useful for checking HTML attribute values like `type="hidden"` or `role="button"`
/// where the comparison should be case-insensitive per HTML spec.
pub fn attribute_value_equals_ignore_case(attribute: &AnyHtmlAttribute, expected: &str) -> bool {
    attribute
        .as_static_value()
        .is_some_and(|value| value.text().eq_ignore_ascii_case(expected))
}

// ============================================================================
// Element-level helpers (public)
// ============================================================================

/// Returns `true` if the element is hidden from assistive technologies.
///
/// An element is hidden from screen readers when:
/// - It has a truthy `aria-hidden` attribute
/// - It is an `<input type="hidden">` element
///
/// Ref:
/// - <https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Attributes/aria-hidden>
/// - <https://developer.mozilla.org/en-US/docs/Web/HTML/Element/input/hidden>
/// - <https://github.com/jsx-eslint/eslint-plugin-jsx-a11y/blob/v6.10.0/src/util/isHiddenFromScreenReader.js>
pub fn is_hidden_from_screen_reader(element: &AnyHtmlTagElement) -> bool {
    if let Some(attr) = element.find_attribute_or_vue_binding("aria-hidden")
        && is_aria_hidden_value_truthy(&attr)
    {
        return true;
    }

    match element.name_value_token() {
        Some(name) if name.text_trimmed() == "input" => {
            if let Some(attr) = element.find_attribute_or_vue_binding("type")
                && attribute_value_equals_ignore_case(&attr, "hidden")
            {
                return true;
            }

            false
        }
        _ => false,
    }
}

/// Strict check: returns `true` only when `aria-hidden="true"` (case-sensitive).
///
/// Unlike [`is_aria_hidden_value_truthy`], this only matches the exact string `"true"`.
///
/// Ref: <https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Attributes/aria-hidden>
pub fn is_aria_hidden_true(element: &AnyHtmlTagElement) -> bool {
    if let Some(attr) = element.find_attribute_or_vue_binding("aria-hidden")
        && is_strict_true_value(&attr)
    {
        return true;
    }

    false
}

/// Returns the `aria-hidden` attribute if it has a truthy value.
///
/// Returns `Some` if present and not `"false"` (case-insensitive), `None` otherwise.
/// Useful for code fixes that need to reference the attribute node.
///
/// Ref: <https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Attributes/aria-hidden>
pub fn get_truthy_aria_hidden_attribute(element: &AnyHtmlTagElement) -> Option<AnyHtmlAttribute> {
    let attribute = element.find_attribute_or_vue_binding("aria-hidden")?;
    if is_aria_hidden_value_truthy(&attribute) {
        Some(attribute)
    } else {
        None
    }
}

/// Returns `true` if the element has the named attribute with a non-empty value.
///
/// Whitespace-only values are considered empty.
pub fn has_non_empty_attribute(element: &AnyHtmlTagElement, name: &str) -> bool {
    let Some(attr) = element.find_attribute_or_vue_binding(name) else {
        return false;
    };

    match attr {
        AnyHtmlAttribute::HtmlAttribute(_) => has_non_empty_value(&attr),
        _ => true,
    }
}

/// Returns `true` if the element has all of the named attributes with non-empty values.
///
/// Whitespace-only values are considered empty. Returns `false` if any attribute is missing or has an empty value.
#[expect(dead_code)]
pub fn has_multiple_non_empty_attribute<const N: usize>(
    element: &AnyHtmlTagElement,
    names: &[&str; N],
) -> bool {
    element
        .find_multiple_attributes_by_name(names)
        .iter()
        .all(|attr| attr.as_ref().is_some_and(has_non_empty_value))
}

/// Returns `true` if the element has **any** of the named attributes with non-empty values.
///
/// Whitespace-only values are considered empty.
pub fn has_any_non_empty_attribute<const N: usize>(
    element: &AnyHtmlTagElement,
    names: &[&str; N],
) -> bool {
    element
        .find_multiple_attributes_by_name(names)
        .iter()
        .any(|attr| attr.as_ref().is_some_and(has_non_empty_value))
}

/// Returns `true` if the element has an accessible name via `aria-label`,
/// `aria-labelledby`, or `title` attributes.
pub fn has_accessible_name(element: &AnyHtmlTagElement) -> bool {
    has_any_non_empty_attribute(element, &["aria-label", "aria-labelledby", "title"])
}

const NAMED_BY: [&str; 3] = ["aria-label", "aria-labelledby", "title"];

const FILLED_BY: [&str; 10] = [
    "ng-bind",
    "ng-bind-html",
    "v-t",
    "v-text",
    "v-html",
    "x-text",
    "x-html",
    "data-bind",
    "data-i18n",
    "[innerhtml]",
];

pub fn may_hold_content(element: &AnyHtmlTagElement) -> bool {
    let name = element.tag_name();
    let is_filled_elsewhere = name
        .is_some_and(|name| name.text().contains('-') || name.text().eq_ignore_ascii_case("slot"));
    is_filled_elsewhere
        || element.attributes().iter().any(|attribute| {
            fills_content(&attribute)
                || is_one_of(&attribute, &NAMED_BY) && has_non_empty_value(&attribute)
        })
}

pub fn fills_content(attribute: &AnyHtmlAttribute) -> bool {
    is_one_of(attribute, &FILLED_BY)
}

fn is_one_of(attribute: &AnyHtmlAttribute, names: &[&str]) -> bool {
    let name = attribute.syntax().first_token();
    name.is_some_and(|name| {
        let name = name.text_trimmed();
        names.iter().any(|known| known.eq_ignore_ascii_case(name))
    })
}

/// Checks if an [`HtmlElement`] has a truthy `aria-hidden` attribute.
///
/// [`HtmlElement`]: biome_html_syntax::HtmlElement
pub fn html_element_has_truthy_aria_hidden(element: &biome_html_syntax::HtmlElement) -> bool {
    if let Some(attr) = element.find_attribute_or_vue_binding("aria-hidden")
        && is_aria_hidden_value_truthy(&attr)
    {
        return true;
    }

    false
}

/// Checks if an [`HtmlSelfClosingElement`] has a truthy `aria-hidden` attribute.
///
/// [`HtmlSelfClosingElement`]: biome_html_syntax::HtmlSelfClosingElement
pub fn html_self_closing_element_has_truthy_aria_hidden(
    element: &biome_html_syntax::HtmlSelfClosingElement,
) -> bool {
    if let Some(attr) = element.find_attribute_or_vue_binding("aria-hidden")
        && is_aria_hidden_value_truthy(&attr)
    {
        return true;
    }

    false
}

/// Checks if an [`HtmlSelfClosingElement`] has an accessible name via `aria-label`,
/// `aria-labelledby`, or `title` attributes.
///
/// [`HtmlSelfClosingElement`]: biome_html_syntax::HtmlSelfClosingElement
pub fn html_self_closing_element_has_accessible_name(
    element: &biome_html_syntax::HtmlSelfClosingElement,
) -> bool {
    if let Some(attr) = element.find_attribute_or_vue_binding("aria-label")
        && has_non_empty_value(&attr)
    {
        return true;
    }

    if let Some(attr) = element.find_attribute_or_vue_binding("aria-labelledby")
        && has_non_empty_value(&attr)
    {
        return true;
    }

    if let Some(attr) = element.find_attribute_or_vue_binding("title")
        && has_non_empty_value(&attr)
    {
        return true;
    }

    false
}

/// Checks if an [`HtmlSelfClosingElement`] has the named attribute with a non-empty value.
///
/// [`HtmlSelfClosingElement`]: biome_html_syntax::HtmlSelfClosingElement
pub fn html_self_closing_element_has_non_empty_attribute(
    element: &biome_html_syntax::HtmlSelfClosingElement,
    name: &str,
) -> bool {
    if let Some(attr) = element.find_attribute_or_vue_binding(name)
        && has_non_empty_value(&attr)
    {
        return true;
    }

    false
}

/// Check if the element is `contentEditable`
///
/// Ref:
/// - https://developer.mozilla.org/en-US/docs/Web/HTML/Global_attributes/contenteditable
/// - https://github.com/jsx-eslint/eslint-plugin-jsx-a11y/blob/v6.10.0/src/util/isContentEditable.js
pub fn is_content_editable(element: &AnyHtmlTagElement) -> bool {
    if let Some(attr) = element.find_attribute_or_vue_binding("contenteditable")
        && is_strict_true_value(&attr)
    {
        return true;
    }

    false
}

/// Check if the element contains event handler
pub fn has_event_handler(handler_types: &[&str], element: &AnyHtmlTagElement) -> bool {
    element.attributes().iter().any(|attribute| {
        match attribute {
            AnyHtmlAttribute::HtmlAttribute(html_attribute) => html_attribute
                .name()
                .ok()
                .and_then(|name| name.value_token().ok())
                .is_some_and(|value_token| {
                    matches_event_handler(handler_types, value_token.text_trimmed())
                }),

            AnyHtmlAttribute::AnyVueDirective(vue) => match vue {
                // @name="..."
                AnyVueDirective::VueVOnShorthandDirective(d) => d
                    .arg()
                    .ok()
                    .and_then(|arg| arg.as_vue_static_argument().cloned())
                    .and_then(|s| s.name_token().ok())
                    .is_some_and(|t| matches_event_handler(handler_types, t.text_trimmed())),

                // v-on:name="..."
                AnyVueDirective::VueDirective(d) => {
                    let is_event_handling = d
                        .name_token()
                        .is_ok_and(|t| t.text_trimmed().eq_ignore_ascii_case("v-on"));
                    is_event_handling
                        && d.arg()
                            .and_then(|arg| arg.arg())
                            .and_then(|arg| arg.as_vue_static_argument().cloned())
                            .and_then(|s| s.name_token().ok())
                            .is_some_and(|t| matches_event_handler(handler_types, t.text_trimmed()))
                }

                _ => false,
            },
            _ => false,
        }
    })
}

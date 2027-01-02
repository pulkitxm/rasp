mod a11y;
pub mod lint;
pub mod services;

use std::ops::Range;
use std::sync::Arc;

use biome_analyze::RuleAction;
use biome_aria::AriaRoles;
use biome_html_parser::HtmlParserOptions;
use biome_html_syntax::{HtmlAttribute, HtmlElement, HtmlLanguage, HtmlSyntaxToken};
use biome_languages::HtmlFileSource;
use biome_rowan::AstNode as _;
use camino::Utf8Path;

use crate::css::Place;
use crate::native::{Found, rules_for, unread};
use crate::{Change, Problem};

pub(crate) use services::aria::Aria;

pub(crate) type HtmlRuleAction = RuleAction<HtmlLanguage>;

rules_for! {
    HtmlLanguage,
    HtmlSyntaxToken,
    a11y::no_access_key::NoAccessKey,
    a11y::no_ambiguous_anchor_text::NoAmbiguousAnchorText,
    a11y::no_aria_hidden_on_focusable::NoAriaHiddenOnFocusable,
    a11y::no_aria_unsupported_elements::NoAriaUnsupportedElements,
    a11y::no_autofocus::NoAutofocus,
    a11y::no_distracting_elements::NoDistractingElements,
    a11y::no_header_scope::NoHeaderScope,
    a11y::no_interactive_element_to_noninteractive_role::NoInteractiveElementToNoninteractiveRole,
    a11y::no_label_without_control::NoLabelWithoutControl,
    a11y::no_noninteractive_element_interactions::NoNoninteractiveElementInteractions,
    a11y::no_noninteractive_element_to_interactive_role::NoNoninteractiveElementToInteractiveRole,
    a11y::no_noninteractive_tabindex::NoNoninteractiveTabindex,
    a11y::no_positive_tabindex::NoPositiveTabindex,
    a11y::no_redundant_alt::NoRedundantAlt,
    a11y::no_redundant_roles::NoRedundantRoles,
    a11y::no_static_element_interactions::NoStaticElementInteractions,
    a11y::no_svg_without_title::NoSvgWithoutTitle,
    a11y::use_alt_text::UseAltText,
    a11y::use_anchor_content::UseAnchorContent,
    a11y::use_aria_activedescendant_with_tabindex::UseAriaActivedescendantWithTabindex,
    a11y::use_aria_props_for_role::UseAriaPropsForRole,
    a11y::use_aria_props_supported_by_role::UseAriaPropsSupportedByRole,
    a11y::use_button_type::UseButtonType,
    a11y::use_focusable_interactive::UseFocusableInteractive,
    a11y::use_heading_content::UseHeadingContent,
    a11y::use_html_lang::UseHtmlLang,
    a11y::use_iframe_title::UseIframeTitle,
    a11y::use_key_with_click_events::UseKeyWithClickEvents,
    a11y::use_key_with_mouse_events::UseKeyWithMouseEvents,
    a11y::use_media_caption::UseMediaCaption,
    a11y::use_semantic_elements::UseSemanticElements,
    a11y::use_valid_anchor::UseValidAnchor,
    a11y::use_valid_aria_props::UseValidAriaProps,
    a11y::use_valid_aria_role::UseValidAriaRole,
    a11y::use_valid_aria_values::UseValidAriaValues,
    a11y::use_valid_autocomplete::UseValidAutocomplete,
    a11y::use_valid_lang::UseValidLang,
    correctness::no_duplicate_attributes::NoDuplicateAttributes,
    correctness::no_restricted_elements::NoRestrictedElements,
    performance::no_sync_scripts::NoSyncScripts,
    security::no_script_url::NoScriptUrl,
    security::use_iframe_sandbox::UseIframeSandbox,
}

pub fn problems(text: &str, path: &Utf8Path, rules: &Rules) -> Result<Vec<Found>, Problem> {
    let source = HtmlFileSource::try_from(path).unwrap_or_else(|_| HtmlFileSource::html());
    let parsed = biome_html_parser::parse_html(text, HtmlParserOptions::from(&source));
    if parsed.has_errors() {
        return Err(unread(parsed.diagnostics().first()));
    }
    let mut found = run(text, parsed.tree(), rules, |services| {
        services.insert_service(source);
        services.insert_service(Arc::new(AriaRoles));
    });
    for change in found.iter_mut().filter_map(|one| one.problem.fix.as_mut()) {
        if joins_what_is_left(text, change) {
            change.text.push(' ');
        }
    }
    Ok(found)
}

fn joins_what_is_left(text: &str, change: &Change) -> bool {
    let Some((before, rest)) = text.split_at_checked(change.start) else {
        return false;
    };
    let Some((gone, after)) = rest.split_at_checked(change.end - change.start) else {
        return false;
    };
    let is_attribute = change.text.is_empty()
        && !gone.trim_start().starts_with('<')
        && before.chars().next_back() != gone.chars().next_back();
    let has_space = |c: char| c.is_ascii_whitespace();
    is_attribute
        && !before.ends_with(has_space)
        && match after.chars().next() {
            Some('/') => !before.ends_with(['"', '\'']),
            Some(next) => next != '>' && !has_space(next),
            None => false,
        }
}

pub fn styles(text: &str, path: &Utf8Path) -> Result<Vec<(Range<usize>, Place)>, Problem> {
    let source = HtmlFileSource::try_from(path).unwrap_or_else(|_| HtmlFileSource::html());
    let parsed = biome_html_parser::parse_html(text, HtmlParserOptions::from(&source));
    if parsed.has_errors() {
        return Err(unread(parsed.diagnostics().first()));
    }
    let nodes = parsed.tree().syntax().descendants();
    Ok(nodes
        .filter_map(|node| {
            let element = HtmlElement::cast_ref(&node).and_then(|element| of_element(&element));
            element.or_else(|| of_attribute(&HtmlAttribute::cast(node)?))
        })
        .collect())
}

fn of_element(element: &HtmlElement) -> Option<(Range<usize>, Place)> {
    if !element.is_style_tag() || element.has_attribute_with_value("lang", "scss") {
        return None;
    }
    let content = element.children().into_iter().next()?;
    let content = content.as_any_html_content()?.as_html_embedded_content()?;
    let range = content.value_token().ok()?.text_range();
    Some((range.start().into()..range.end().into(), Place::Element))
}

fn of_attribute(attribute: &HtmlAttribute) -> Option<(Range<usize>, Place)> {
    let name = attribute.name().ok()?.value_token().ok()?;
    if !name.text_trimmed().eq_ignore_ascii_case("style") {
        return None;
    }
    let value = attribute.initializer()?.value().ok()?;
    let value = value.as_html_string()?;
    let token = value.value_token().ok()?;
    let range = value
        .inner_string_text()
        .ok()?
        .source_range(token.text_range());
    Some((range.start().into()..range.end().into(), Place::Attribute))
}

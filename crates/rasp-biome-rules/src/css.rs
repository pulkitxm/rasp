pub mod baseline;
mod fallback;
mod fonts;
mod leniency;
pub mod lint;
mod services;
mod utils;

use std::borrow::Cow;

use biome_analyze::RuleAction;
use biome_css_parser::CssParserOptions;
use biome_css_syntax::{CssLanguage, CssSyntaxKind, CssSyntaxNode, CssSyntaxToken};
use biome_languages::CssFileSource;
use biome_languages::css::{CssEmbeddingKind, EmbeddingHtmlKind};
use biome_rowan::{AstNode as _, Direction, TextRange, WalkEvent};
use camino::Utf8Path;

use crate::Problem;
use crate::native::{Found, rules_for, unread};

pub(crate) type CssRuleAction = RuleAction<CssLanguage>;

rules_for! {
    CssLanguage,
    CssSyntaxToken,
    a11y::use_generic_font_names::UseGenericFontNames,
    complexity::no_excessive_selector_classes::NoExcessiveSelectorClasses,
    complexity::no_important_styles::NoImportantStyles,
    correctness::no_invalid_direction_in_linear_gradient::NoInvalidDirectionInLinearGradient,
    correctness::no_invalid_grid_areas::NoInvalidGridAreas,
    correctness::no_invalid_position_at_import_rule::NoInvalidPositionAtImportRule,
    correctness::no_missing_var_function::NoMissingVarFunction,
    correctness::no_unknown_function::NoUnknownFunction,
    correctness::no_unknown_media_feature_name::NoUnknownMediaFeatureName,
    correctness::no_unknown_property::NoUnknownProperty,
    correctness::no_unknown_pseudo_class::NoUnknownPseudoClass,
    correctness::no_unknown_pseudo_element::NoUnknownPseudoElement,
    correctness::no_unknown_type_selector::NoUnknownTypeSelector,
    correctness::no_unknown_unit::NoUnknownUnit,
    correctness::no_unmatchable_anb_selector::NoUnmatchableAnbSelector,
    style::no_descending_specificity::NoDescendingSpecificity,
    suspicious::no_deprecated_media_type::NoDeprecatedMediaType,
    suspicious::no_duplicate_at_import_rules::NoDuplicateAtImportRules,
    suspicious::no_duplicate_custom_properties::NoDuplicateCustomProperties,
    suspicious::no_duplicate_font_names::NoDuplicateFontNames,
    suspicious::no_duplicate_properties::NoDuplicateProperties,
    suspicious::no_duplicate_selectors::NoDuplicateSelectors,
    suspicious::no_duplicate_selectors_keyframe_block::NoDuplicateSelectorsKeyframeBlock,
    suspicious::no_empty_block::NoEmptyBlock,
    suspicious::no_empty_source::NoEmptySource,
    suspicious::no_important_in_keyframe::NoImportantInKeyframe,
    suspicious::no_irregular_whitespace::NoIrregularWhitespace,
    suspicious::no_shorthand_property_overrides::NoShorthandPropertyOverrides,
    suspicious::no_unknown_at_rules::NoUnknownAtRules,
    suspicious::no_useless_escape_in_string::NoUselessEscapeInString,
    suspicious::use_baseline::UseBaseline,
}

const MARKS: (&str, &str) = ("<!--", "-->");
const MARKS_OF_A_DRAWING: (&str, &str) = ("<![CDATA[", "]]>");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Attribute,
    Drawing,
    Element,
}

pub fn problems(text: &str, path: &Utf8Path, rules: &Rules) -> Result<Vec<Found>, Problem> {
    let source = CssFileSource::try_from(path).unwrap_or_else(|_| CssFileSource::css());
    let is_module = path.as_str().ends_with(".module.css");
    checked(&without_marks(text, MARKS), source, is_module, rules)
}

pub fn problems_in_page(text: &str, place: Place, rules: &Rules) -> Result<Vec<Found>, Problem> {
    let kind = match place {
        Place::Attribute => CssEmbeddingKind::HtmlStyleAttribute,
        Place::Drawing | Place::Element => CssEmbeddingKind::Html(EmbeddingHtmlKind::Html),
    };
    let marks = match place {
        Place::Drawing => MARKS_OF_A_DRAWING,
        Place::Attribute | Place::Element => MARKS,
    };
    let source = CssFileSource::css().with_embedding_kind(kind);
    let text = if place == Place::Drawing {
        without_comments(text)
    } else {
        Cow::Borrowed(text)
    };
    checked(&without_marks(&text, marks), source, false, rules)
}

fn without_comments(text: &str) -> Cow<'_, str> {
    let (open, close) = MARKS;
    if !text.contains(open) || text.contains(MARKS_OF_A_DRAWING.0) {
        return Cow::Borrowed(text);
    }
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(open) {
        let Some((comment, behind)) = after.split_once(close) else {
            break;
        };
        plain.push_str(before);
        let blank = |c: char| if c == '\n' { "\n" } else { " " }.repeat(c.len_utf8());
        plain.extend(
            [open, comment, close]
                .into_iter()
                .flat_map(str::chars)
                .map(blank),
        );
        rest = behind;
    }
    plain.push_str(rest);
    Cow::Owned(plain)
}

pub const TOO_MANY_SELECTORS: &str =
    "the nested rules stand for too many or too long selectors, so the file is not checked";

fn too_many_selectors(root: &CssSyntaxNode) -> Option<TextRange> {
    const MOST: usize = 100_000;
    const LONGEST: usize = 10_000_000;
    let mut around: Vec<(usize, usize)> = Vec::new();
    let mut all = (0_usize, 0_usize);
    for event in root.preorder() {
        let (WalkEvent::Enter(node) | WalkEvent::Leave(node)) = &event;
        if !matches!(
            node.kind(),
            CssSyntaxKind::CSS_QUALIFIED_RULE | CssSyntaxKind::CSS_NESTED_QUALIFIED_RULE
        ) {
            continue;
        }
        if matches!(event, WalkEvent::Leave(_)) {
            around.pop();
            continue;
        }
        let (own, length, parents) = node.first_child().map_or((1, 0, 1), |list| {
            let parents = list.children().map(|selector| {
                let tokens = selector.descendants_tokens(Direction::Next);
                let named = tokens.filter(|token| token.kind() == CssSyntaxKind::AMP);
                named.count().max(1)
            });
            let length = usize::from(list.text_trimmed_range().len());
            (list.children().count().max(1), length, parents.sum())
        });
        let Some((many, long)) = around.last() else {
            around.push((own, length));
            continue;
        };
        let resolved = (
            many.saturating_mul(own),
            many.saturating_mul(length)
                .saturating_add(long.saturating_mul(parents)),
        );
        all.0 = all.0.saturating_add(resolved.0);
        all.1 = all.1.saturating_add(resolved.1);
        if all.0 > MOST || all.1 > LONGEST {
            return Some(node.text_trimmed_range());
        }
        around.push(resolved);
    }
    None
}

fn checked(
    text: &str,
    source: CssFileSource,
    is_module: bool,
    rules: &Rules,
) -> Result<Vec<Found>, Problem> {
    let plain = CssParserOptions::default().allow_tailwind_directives();
    let modules = plain.allow_css_modules();
    let parse = |text: &str| {
        let parsed =
            biome_css_parser::parse_css(text, source, if is_module { modules } else { plain });
        if is_module || !parsed.has_errors() {
            return parsed;
        }
        let as_module = biome_css_parser::parse_css(text, source, modules);
        if as_module.has_errors() {
            parsed
        } else {
            as_module
        }
    };
    let strict = parse(text);
    let (parsed, text) = if strict.has_errors() {
        let again = leniency::parse_again(text, parse);
        let parsed = again.ok_or_else(|| unread(strict.diagnostics().first()))?;
        let read = parsed.tree().syntax().to_string();
        (parsed, Cow::Owned(read))
    } else {
        (strict, Cow::Borrowed(text))
    };
    if let Some(place) = too_many_selectors(parsed.tree().syntax()) {
        return Err(Problem {
            start: place.start().into(),
            end: place.end().into(),
            message: TOO_MANY_SELECTORS.to_owned(),
            fix: None,
        });
    }
    Ok(run(&text, parsed.tree(), rules, |services| {
        services.insert_service(source);
    }))
}

fn without_marks<'t>(text: &'t str, (open, close): (&str, &str)) -> Cow<'t, str> {
    if !text.trim_start().starts_with(open) {
        return Cow::Borrowed(text);
    }
    let bare = text.replacen(open, &" ".repeat(open.len()), 1);
    let end = bare.trim_end();
    Cow::Owned(match end.strip_suffix(close) {
        Some(before) => format!("{before}{}{}", " ".repeat(close.len()), &bare[end.len()..]),
        None => bare,
    })
}

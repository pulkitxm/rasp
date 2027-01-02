use std::collections::BTreeSet;

use biome_css_syntax::{CssDeclaration, CssSyntaxKind, CssSyntaxToken};
use biome_rowan::{AstNode, Direction};

use super::utils::vender_prefix;

const LATER_KEYWORDS: [&str; 33] = [
    "anywhere",
    "balance",
    "break-spaces",
    "clip",
    "contents",
    "end",
    "fill-available",
    "fit-content",
    "flex",
    "flow-root",
    "grab",
    "grabbing",
    "grid",
    "hand",
    "initial",
    "inline-flex",
    "inline-grid",
    "isolate",
    "match-parent",
    "max-content",
    "min-content",
    "plaintext",
    "pretty",
    "revert",
    "revert-layer",
    "start",
    "sticky",
    "stretch",
    "subgrid",
    "system-ui",
    "unset",
    "zoom-in",
    "zoom-out",
];

const OLD_UNITS: [&str; 13] = [
    "%", "cm", "deg", "em", "ex", "in", "mm", "ms", "pc", "pt", "px", "s", "url(",
];

const NEW_FUNCTIONS: [&str; 20] = [
    "clamp(",
    "color(",
    "color-mix(",
    "conic-gradient(",
    "contrast-color(",
    "env(",
    "fit-content(",
    "hwb(",
    "image-set(",
    "lab(",
    "lch(",
    "light-dark(",
    "max(",
    "min(",
    "oklab(",
    "oklch(",
    "repeating-conic-gradient(",
    "round(",
    "calc-size(",
    "var(",
];

const NEW_UNITS: [&str; 8] = ["cqb", "cqh", "cqi", "cqw", "dv", "lv", "sv", "rlh"];

pub(crate) fn is_fallback(before: &CssDeclaration, after: &CssDeclaration) -> bool {
    let is_smallest_size = before.important().is_some()
        && after.important().is_none()
        && tokens(before)
            .next()
            .is_some_and(|value| value.text_trimmed().eq_ignore_ascii_case("auto"));
    if parts(before) < parts(after) || is_smallest_size {
        return true;
    }
    let (before, after) = (signature(before), signature(after));
    if before
        .difference(&after)
        .any(|name| is_of_one_browser(name))
    {
        return true;
    }
    let newest = |these: &BTreeSet<String>, those: &BTreeSet<String>| {
        these.difference(those).map(|name| age(name)).max()
    };
    newest(&after, &before).is_some_and(|added| {
        added > 0 && newest(&before, &after).is_none_or(|dropped| added >= dropped)
    })
}

fn is_of_one_browser(name: &str) -> bool {
    !vender_prefix(name).is_empty() || name.contains('\\') || name.starts_with("progid")
}

fn age(name: &str) -> u8 {
    if OLD_UNITS.contains(&name) {
        0
    } else if NEW_FUNCTIONS.contains(&name) || NEW_UNITS.iter().any(|unit| name.starts_with(unit)) {
        2
    } else {
        1
    }
}

pub(crate) fn without_prefix(name: &str) -> &str {
    name.strip_prefix(vender_prefix(name)).unwrap_or(name)
}

fn parts(declaration: &CssDeclaration) -> usize {
    let value = declaration
        .property()
        .ok()
        .and_then(|property| property.as_css_generic_property()?.value().ok());
    value.map_or(0, |value| value.syntax().children().count())
}

pub(crate) fn takes_utility_value(declaration: &CssDeclaration) -> bool {
    tokens(declaration).any(|token| matches!(token.text_trimmed(), "--value" | "--modifier"))
}

fn tokens(declaration: &CssDeclaration) -> impl Iterator<Item = CssSyntaxToken> {
    declaration
        .syntax()
        .descendants_tokens(Direction::Next)
        .skip_while(|token| token.kind() != CssSyntaxKind::COLON)
        .skip(1)
}

fn signature(declaration: &CssDeclaration) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut before = String::new();
    let mut inside_calc = 0_usize;
    let is_outline = declaration
        .syntax()
        .first_token()
        .is_some_and(|name| name.text_trimmed().eq_ignore_ascii_case("outline"));
    for token in tokens(declaration) {
        let name = token.text_trimmed().to_ascii_lowercase();
        let parent = token.parent().map(|node| node.kind());
        match token.kind() {
            CssSyntaxKind::L_PAREN => {
                if before == "calc" && inside_calc > 0 {
                    found.insert("calc(calc(".to_owned());
                }
                if before == "calc" || inside_calc > 0 {
                    inside_calc += 1;
                }
                if before.ends_with(|last: char| last.is_ascii_alphanumeric()) {
                    found.insert(format!("{before}("));
                }
            }
            CssSyntaxKind::R_PAREN => inside_calc = inside_calc.saturating_sub(1),
            _ if is_outline && name == "auto" => {
                found.insert(name.clone());
            }
            CssSyntaxKind::COMMA | CssSyntaxKind::SLASH => {
                found.insert(name.clone());
            }
            _ if name.contains('\\') || name.starts_with("progid") => {
                found.insert(name.clone());
            }
            _ if matches!(
                parent,
                Some(
                    CssSyntaxKind::CSS_REGULAR_DIMENSION
                        | CssSyntaxKind::CSS_UNKNOWN_DIMENSION
                        | CssSyntaxKind::CSS_PERCENTAGE
                )
            ) =>
            {
                if !name
                    .starts_with(|letter: char| letter.is_ascii_digit() || ".+-".contains(letter))
                {
                    found.insert(name.clone());
                }
            }
            _ if parent == Some(CssSyntaxKind::CSS_COLOR) => {
                if matches!(name.len(), 4 | 8) {
                    found.insert("#alpha".to_owned());
                }
            }
            _ if !vender_prefix(&name).is_empty() || LATER_KEYWORDS.contains(&name.as_str()) => {
                found.insert(name.clone());
            }
            _ => {}
        }
        before = name;
    }
    found
}

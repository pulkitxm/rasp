use std::collections::BTreeSet;

use biome_css_syntax::{CssDeclaration, CssSyntaxKind, CssSyntaxToken};
use biome_rowan::{AstNode, Direction};

use super::utils::vender_prefix;

/// Keywords that came later than the property, so an older one is often written before them.
const LATER_KEYWORDS: [&str; 31] = [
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
    "zoom-in",
    "zoom-out",
];

/// Tells whether the first of two declarations of a property is there for browsers that cannot read
/// the second one: the two values have another number of parts, or they use other units, functions
/// or keywords of a browser.
pub(crate) fn is_fallback(before: &CssDeclaration, after: &CssDeclaration) -> bool {
    parts(before) != parts(after) || signature(before) != signature(after)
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

/// Tells whether a value takes what the name of a Tailwind utility holds. Such a declaration is
/// left out when it does not fit, so several of them can stand together.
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
    for token in tokens(declaration) {
        let name = token.text_trimmed().to_ascii_lowercase();
        let parent = token.parent().map(|node| node.kind());
        match token.kind() {
            CssSyntaxKind::L_PAREN => {
                found.insert(format!("{before}("));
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

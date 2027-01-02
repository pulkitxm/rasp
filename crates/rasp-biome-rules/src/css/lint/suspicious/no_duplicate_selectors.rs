use std::collections::hash_map::Entry;
use std::rc::Rc;

use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_css_semantic::model::{AnyCssSelectorLike, AnyRuleStart, selector_tokens};
use biome_css_syntax::{
    AnyCssLayer, AnyCssRoot, CssAtRule, CssLayerAtRule, CssRelativeSelector, CssSyntaxKind,
};
use biome_diagnostics::Severity;
use biome_rowan::{AstNode, TextRange};
use rustc_hash::FxHashMap;

use biome_rule_options::no_duplicate_selectors::NoDuplicateSelectorsOptions;

use crate::css::services::semantic::Semantic;

const MAX_RESOLVED_SELECTORS: usize = 512;

declare_lint_rule! {
    /// Disallow duplicate selectors.
    ///
    /// Two rules are duplicates when their selectors target the same elements within the same
    /// surrounding at-rules. The comparison treats equivalent spellings as equal:
    ///
    /// - whitespace differences are ignored;
    /// - HTML element names are compared without case (`DIV` equals `div`);
    /// - the order of combined parts is ignored (`.a.b` equals `.b.a`);
    /// - the order of a selector list is ignored (`.a, .b` equals `.b, .a`).
    ///
    /// Nested selectors are expanded before comparison. For example, `a { & b {} }` is compared as
    /// `a b`. A selector inside an at-rule such as `@media` is compared only with selectors inside
    /// the same at-rule, not with a matching selector at the top level. Two `@layer` blocks with the
    /// same name are one layer, and a selector in one layer is not compared with the same selector
    /// in another layer.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// .foo {}
    /// .foo {}
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// .foo, .bar {}
    /// .bar, .foo {}
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// a b {}
    /// a {
    ///   & b {}
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// .foo {}
    /// .bar {}
    /// ```
    ///
    /// ```css
    /// .foo {}
    /// @media (min-width: 600px) {
    ///   .foo {}
    /// }
    /// ```
    ///
    /// ```css
    /// .foo {
    ///   .foo {}
    /// }
    /// ```
    ///
    pub NoDuplicateSelectors {
        version: "2.4.9",
        name: "noDuplicateSelectors",
        language: "css",
        recommended: false,
        severity: Severity::Warning,
        sources: &[RuleSource::Stylelint("no-duplicate-selectors").same()],
    }
}

/// A single diagnostic: the duplicate rule's range and the first occurrence's range.
#[derive(Debug)]
pub struct DuplicateSelectorList {
    /// Range of the rule whose selector list is a duplicate.
    duplicate_range: TextRange,
    /// Range of the first rule with this selector list.
    first_range: TextRange,
    /// The selector list with nesting resolved (for the diagnostic message).
    list: String,
}

type Token = (CssSyntaxKind, Rc<str>);

fn kind_of_combinator(kind: CssSyntaxKind) -> bool {
    matches!(
        kind,
        CssSyntaxKind::CSS_SPACE_LITERAL
            | CssSyntaxKind::R_ANGLE
            | CssSyntaxKind::PLUS
            | CssSyntaxKind::TILDE
            | CssSyntaxKind::PIPE2
    )
}

fn space() -> Token {
    (CssSyntaxKind::CSS_SPACE_LITERAL, Rc::from(" "))
}

/// The tokens of a selector, with the combinator that a nested selector can start with.
fn own_tokens(node: &AnyCssSelectorLike) -> Vec<Token> {
    let combinator = node
        .syntax()
        .parent()
        .and_then(CssRelativeSelector::cast)
        .and_then(|relative| relative.combinator());
    combinator
        .into_iter()
        .chain(selector_tokens(node))
        .map(|token| (token.kind(), Rc::from(token.text_trimmed())))
        .collect()
}

/// Puts the selectors of the rule around it into a nested selector.
fn resolve(own: &[Token], parents: &[Vec<Token>]) -> Vec<Vec<Token>> {
    let starts_with_combinator = own
        .first()
        .is_some_and(|(kind, _)| kind_of_combinator(*kind));
    let names_parent = own.iter().any(|(kind, _)| *kind == CssSyntaxKind::AMP);
    parents
        .iter()
        .map(|parent| {
            let mut tokens = Vec::with_capacity(parent.len() + own.len() + 1);
            if starts_with_combinator || !names_parent {
                tokens.extend(parent.iter().cloned());
            }
            if !starts_with_combinator && !names_parent {
                tokens.push(space());
            }
            for token in own {
                if token.0 == CssSyntaxKind::AMP {
                    tokens.extend(parent.iter().cloned());
                } else {
                    tokens.push(token.clone());
                }
            }
            tokens
        })
        .collect()
}

fn push_text(text: &mut String, (kind, token): &Token) {
    if kind_of_combinator(*kind) && *kind != CssSyntaxKind::CSS_SPACE_LITERAL {
        text.extend([" ", token, " "]);
    } else if *kind == CssSyntaxKind::COMMA {
        text.push_str(", ");
    } else {
        text.push_str(token);
    }
}

fn as_text(tokens: &[Token]) -> String {
    let mut text = String::new();
    for token in tokens {
        push_text(&mut text, token);
    }
    text
}

fn is_pseudo_element(part: &str) -> bool {
    part.starts_with("::")
        || [":before", ":after", ":first-line", ":first-letter"]
            .iter()
            .any(|name| part.eq_ignore_ascii_case(name))
}

/// Adds the parts of a compound selector in an order that does not depend on the source. What
/// follows a pseudo-element belongs to it, so that part keeps its order.
fn push_sorted(text: &mut String, parts: &mut Vec<String>) {
    let sorted_from = usize::from(
        parts
            .first()
            .is_some_and(|part| !part.starts_with(['.', '#', '[', ':', '&'])),
    );
    let sorted_to = parts
        .iter()
        .position(|part| is_pseudo_element(part))
        .unwrap_or(parts.len());
    if let Some(parts) = parts.get_mut(sorted_from..sorted_to) {
        parts.sort_unstable();
    }
    text.extend(parts.drain(..));
}

fn normalized(tokens: &[Token]) -> String {
    let mut text = String::new();
    let mut parts: Vec<String> = Vec::new();
    let mut depth = 0_usize;
    for token in tokens {
        let (kind, name) = token;
        if depth == 0 && kind_of_combinator(*kind) {
            push_sorted(&mut text, &mut parts);
            push_text(&mut text, token);
            continue;
        }
        let starts_part = depth == 0
            && matches!(
                kind,
                CssSyntaxKind::DOT
                    | CssSyntaxKind::HASH
                    | CssSyntaxKind::L_BRACK
                    | CssSyntaxKind::COLON
                    | CssSyntaxKind::COLON2
            );
        let is_type = parts.is_empty() && *kind == CssSyntaxKind::IDENT;
        if starts_part || parts.is_empty() {
            parts.push(String::new());
        }
        if let Some(part) = parts.last_mut() {
            if is_type {
                part.push_str(&name.to_lowercase());
            } else {
                push_text(part, token);
            }
        }
        match kind {
            CssSyntaxKind::L_PAREN | CssSyntaxKind::L_BRACK => depth += 1,
            CssSyntaxKind::R_PAREN | CssSyntaxKind::R_BRACK => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    push_sorted(&mut text, &mut parts);
    text
}

/// The at-rules around a rule. Blocks of a layer with the same name are one place, every other
/// at-rule is a place of its own.
fn surroundings(rule: &AnyRuleStart) -> String {
    let mut text = String::new();
    for at_rule in rule
        .syntax()
        .ancestors()
        .skip(1)
        .filter_map(CssAtRule::cast)
    {
        let layer = at_rule
            .rule()
            .ok()
            .and_then(|rule| CssLayerAtRule::cast(rule.into_syntax()))
            .and_then(|layer| layer.layer().ok());
        let name = match &layer {
            Some(AnyCssLayer::CssLayerDeclaration(layer)) => layer.references().to_trimmed_string(),
            _ => String::new(),
        };
        if name.is_empty() {
            let start = u32::from(at_rule.syntax().text_trimmed_range().start());
            text.push_str(&format!("{start};"));
        } else {
            text.push_str(&format!("@{name};"));
        }
    }
    text
}

impl Rule for NoDuplicateSelectors {
    type Query = Semantic<AnyCssRoot>;
    type State = DuplicateSelectorList;
    type Signals = Box<[Self::State]>;
    type Options = NoDuplicateSelectorsOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let model = ctx.model();
        let root = ctx.root();

        let mut seen: FxHashMap<(String, String), TextRange> = FxHashMap::default();
        let mut duplicates = Vec::new();
        let nothing: Rc<[Vec<Token>]> = Rc::from([]);
        let mut stack: Vec<_> = model
            .rules()
            .iter()
            .rev()
            .map(|rule| (rule.id(), nothing.clone()))
            .collect();

        while let Some((rule_id, parents)) = stack.pop() {
            let Some(rule) = model.get_rule_by_id(&rule_id) else {
                continue;
            };
            let mut nodes: Vec<_> = rule.selectors().iter().map(|one| one.node()).collect();
            nodes.dedup();
            if nodes.is_empty() {
                let children = rule.child_ids().iter().rev();
                stack.extend(children.map(|child| (*child, parents.clone())));
                continue;
            }
            if nodes.len() * parents.len() > MAX_RESOLVED_SELECTORS {
                continue;
            }
            let selectors: Rc<[Vec<Token>]> = nodes
                .iter()
                .flat_map(|node| {
                    let own = own_tokens(node);
                    if parents.is_empty() {
                        vec![own]
                    } else {
                        resolve(&own, &parents)
                    }
                })
                .collect();
            let children = rule.child_ids().iter().rev();
            stack.extend(children.map(|child| (*child, selectors.clone())));

            let list: Vec<String> = selectors.iter().map(|one| as_text(one)).collect();
            if list
                .iter()
                .any(|one| one.contains('%') || one.contains("#{"))
            {
                continue;
            }
            let mut key: Vec<String> = selectors.iter().map(|one| normalized(one)).collect();
            key.sort_unstable();
            let place = surroundings(&rule.node(&root));
            let range = rule.range(&root);
            match seen.entry((place, key.join(", "))) {
                Entry::Occupied(first) => duplicates.push(DuplicateSelectorList {
                    duplicate_range: range,
                    first_range: *first.get(),
                    list: list.join(", "),
                }),
                Entry::Vacant(entry) => {
                    entry.insert(range);
                }
            }
        }

        duplicates.into_boxed_slice()
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                state.duplicate_range,
                markup! {
                    "Duplicate selector list \""<Emphasis>{state.list.as_str()}</Emphasis>"\"."
                },
            )
            .detail(
                state.first_range,
                markup! {
                    "It was first defined here."
                },
            )
            .note(markup! {
                "Declarations in the later rule can silently override the earlier ones, and duplicated rules make the stylesheet harder to maintain."
            })
            .note(markup! {
                "Remove or merge the duplicate rule to keep the stylesheet clean."
            }),
        )
    }
}

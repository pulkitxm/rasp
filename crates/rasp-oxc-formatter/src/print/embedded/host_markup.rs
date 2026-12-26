//! [`crate::format_to_ir`]'s `preformatted`: the host's markup in the code (Astro's `{a && <b>…</b>}`),
//! which the code holds as an element of its own, found by its offset (Astro's `<x/>`, of the markup's line breaks;
//! parsed as TSX, where `.ts` reads a type assertion):
//! it lays out as the element it is (its parens, comments and parent's layout),
//! its content the IR the host formatted first, so every layout decision sees the real content
//! (a call's arguments and a member chain read whether it breaks, a template literal's `${}` removes its soft lines).
//! What JS prints as written prints as the host wrote it: a suppressed node from the host's source ([`verbatim`], `Preformatted::runs`),
//! a JSX text's words as the texts the host masks print ([`printed_pieces`], `Preformatted::masked`).
//!
//! Asked from one line where the JSX printer writes an element or an attribute, and where JS prints the code as written (find them by `host_markup::`).

use oxc_ast::ast::{JSXAttributeItem, JSXElement, JSXElementName};
use oxc_formatter_core::{FormatElement, PartKind};
use oxc_span::{GetSpan, Span};

use crate::{
    ast_nodes::{AstNode, AstNodes},
    formatter::{JsFormatter, prelude::*},
    write,
};

/// `span` as it prints as written: as the host wrote it where the code holds its syntax ([`crate::formatter::HostText`]), the source's otherwise.
/// A printer writing the code as written goes through this: a slice of the source would print the host's masks.
pub fn verbatim<'a>(span: Span, f: &mut JsFormatter<'_, 'a>) -> &'a str {
    let source_text = f.source_text();
    f.context_mut()
        .host_text_mut()
        .and_then(|host| host.verbatim(span))
        .unwrap_or_else(|| source_text.text_for(&span))
}

/// `span` of a JSX text as it prints, in pieces, where the host masks a text in it; `None` otherwise, which prints as the code.
pub fn printed_pieces<'a>(span: Span, f: &JsFormatter<'_, 'a>) -> Option<Vec<&'a str>> {
    let host = f.context().host_text().filter(|host| !host.preformatted.masked.is_empty())?;
    let source_text = f.source_text();
    host.printed_pieces(span, |from, to| source_text.slice_range(from, to))
}

pub fn write_pieces<'a>(pieces: Vec<&'a str>, f: &mut JsFormatter<'_, 'a>) {
    for piece in pieces {
        if !is_line_break(piece) {
            write!(f, text(piece));
        } else if piece.matches('\n').count() == 1 {
            write!(f, hard_line_break());
        } else {
            write!(f, empty_line());
        }
    }
}

pub fn is_line_break(piece: &str) -> bool {
    piece.contains('\n') && piece.trim_ascii().is_empty()
}

/// Writes the host's markup the JSX element or attribute starting at `start` stands for, if it is a hole; `false` for any other.
pub fn write_hole(start: u32, f: &mut JsFormatter<'_, '_>) -> bool {
    let Some(ir) = f.context_mut().host_text_mut().and_then(|host| host.take_markup(start)) else {
        return false;
    };
    // A line comment pending before the hole ends before the host's markup, not inside it
    f.write_element(FormatElement::LineSuffixBoundary);
    f.write_elements(ir.iter().cloned());
    true
}

/// `element` is the host's markup children ([`crate::JsxMarkup::children`]): it prints them, not its tags.
pub fn is_children(element: &JSXElement<'_>, f: &JsFormatter<'_, '_>) -> bool {
    f.context().markup_children().is_some_and(|name| {
        matches!(&element.opening_element.name, JSXElementName::Identifier(id) if id.name == name)
    })
}

/// `element` is a hole that hugs the code around it, in no parens, as the host marks it (`Preformatted::unparenthesized`);
/// not one a comment ending its line leads, which goes in parens as JSX's does, so the comment stays on a line of its own before it
/// (a `// prettier-ignore` keeps its next node).
pub fn hugs(element: &JSXElement<'_>, f: &JsFormatter<'_, '_>) -> bool {
    let start = element.span.start;
    let is_bare = f.context().host_text().is_some_and(|host| host.is_unparenthesized(start))
        || matches!(part_kind(element, f), Some(PartKind::Bare | PartKind::GroupAtEnd));
    is_bare && !f.context().comments().has_leading_own_line_comment(start)
}

pub fn is_comment(element: &JSXElement<'_>, f: &JsFormatter<'_, '_>) -> bool {
    part_kind(element, f) == Some(PartKind::Comment)
}

/// `element` is no part of the default slot of a component around it.
pub fn is_out_of_default_slot(element: &JSXElement<'_>, f: &JsFormatter<'_, '_>) -> bool {
    matches!(part_kind(element, f), Some(PartKind::Comment | PartKind::Hoisted | PartKind::Slotted))
        || element.opening_element.attributes.iter().any(|attribute| {
            matches!(attribute, JSXAttributeItem::Attribute(attribute)
            if attribute.is_identifier("slot") && attribute.value.is_some())
        })
}

/// `element` goes in parens whether it breaks or not, as the host asks.
pub fn is_group<'a>(element: &AstNode<'_, 'a, JSXElement<'a>>, f: &JsFormatter<'_, 'a>) -> bool {
    match part_kind(element, f) {
        Some(PartKind::Group) => true,
        Some(PartKind::GroupAtEnd) => ends_code(element, f),
        _ => false,
    }
}

/// As [`is_group`], for an `element` that is all of the code.
pub fn is_group_alone(element: &JSXElement<'_>, f: &JsFormatter<'_, '_>) -> bool {
    matches!(part_kind(element, f), Some(PartKind::Group | PartKind::GroupAtEnd))
}

/// Nothing of the code prints after `element`.
fn ends_code<'a>(element: &AstNode<'_, 'a, JSXElement<'a>>, f: &JsFormatter<'_, 'a>) -> bool {
    let mut span = element.span;
    let mut parent = element.parent();
    loop {
        if f.context().is_embedded_root(parent) {
            return true;
        }
        let is_last = match parent {
            AstNodes::LogicalExpression(node) => node.right.span() == span,
            AstNodes::ConditionalExpression(node) => node.alternate.span() == span,
            AstNodes::AssignmentExpression(node) => node.right.span() == span,
            AstNodes::SequenceExpression(node) => {
                node.expressions.last().is_some_and(|last| last.span() == span)
            }
            AstNodes::ArrowFunctionExpression(_) => true,
            _ => false,
        };
        if !is_last {
            return false;
        }
        span = parent.span();
        parent = parent.parent();
    }
}

fn part_kind(element: &JSXElement<'_>, f: &JsFormatter<'_, '_>) -> Option<PartKind> {
    f.context().host_text()?.part_kinds().get(element.span.start)
}

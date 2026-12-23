//! A host that reads some elements' direct text as written ([`crate::JsxMarkup::reads_raw_text`], Astro's components):
//! the whitespace at an edge of their children is theirs, not a child's, so it prints as written (a line break or none).
//!
//! Asked from one line where the JSX printer lays out an element and splits its children (find them by `host_raw_text::`).

use oxc_allocator::ArenaVec;
use oxc_ast::ast::{JSXAttributeItem, JSXChild, JSXElement, JSXElementName, JSXExpression};

use crate::{
    ast_nodes::{AstNode, AstNodes},
    format_args,
    formatter::{JsFormatContext, JsFormatter, prelude::*},
    print::{
        embedded::host_markup,
        jsx::child_list::{FormatJsxChildList, JsxChildListLayout},
    },
    utils::jsx::{DropsSpaces, JsxChild, is_whitespace_jsx_expression},
    write,
};

/// An edge of a component's children.
#[derive(Clone, Copy)]
enum RawEdge {
    /// A text with no whitespace between it and the tag: no line break goes in.
    Glued,
    /// A text with whitespace there: a line break stays, rendering the space.
    Spaced,
    /// No text: the whitespace there is the compiler's to drop, a line break where it does not fit.
    Free,
}

impl RawEdge {
    fn line(self) -> Option<Line> {
        match self {
            Self::Glued => None,
            Self::Spaced => Some(hard_line_break()),
            Self::Free => Some(soft_line_break()),
        }
    }
}

/// The host reads element `name`'s direct text as written: its children are whitespace sensitive.
pub fn reads_raw_text(name: &JSXElementName<'_>, f: &JsFormatter<'_, '_>) -> bool {
    f.context().reads_raw_text(name)
}

/// The host drops a space between two of `element`'s children that a line break would be, after an expression or at the start before one
/// (`<Card>{a} {b}</Card>` renders `ab` in Astro 7) or where each child has a named slot, as a default slot of a space alone is none:
/// a component's or `<Fragment>`'s. Any other element drops one that only comments are before or after.
pub fn drops_spaces<'a>(element: &JSXElement<'_>, f: &JsFormatter<'_, 'a>) -> DropsSpaces<'a> {
    let name = &element.opening_element.name;
    let is_component = match name {
        JSXElementName::Identifier(_) | JSXElementName::NamespacedName(_) => false,
        JSXElementName::IdentifierReference(name) => !name.name.contains('-'),
        JSXElementName::MemberExpression(_) | JSXElementName::ThisExpression(_) => true,
    };
    if !is_component || !reads_raw_text(name, f) {
        return drops_spaces_beside_comments(f);
    }
    let mut drops = DropsSpaces::Always;
    for child in &element.children {
        let holds_content = match child {
            // A no-break space is no content to the host either
            JSXChild::Text(text) => !text.value.trim().is_empty(),
            JSXChild::Element(child) => {
                !host_markup::is_comment(child, f)
                    && !child.opening_element.attributes.iter().any(|attribute| {
                        matches!(attribute, JSXAttributeItem::Attribute(attribute)
                            if attribute.is_identifier("slot") && attribute.value.is_some())
                    })
            }
            JSXChild::ExpressionContainer(container)
                if is_whitespace_jsx_expression(container, f.context().comments()) =>
            {
                drops = DropsSpaces::OnlySpaceExpressions;
                false
            }
            JSXChild::ExpressionContainer(container) => {
                !matches!(container.expression, JSXExpression::EmptyExpression(_))
            }
            _ => true,
        };
        if holds_content {
            return DropsSpaces::AfterExpressions;
        }
    }
    drops
}

pub fn drops_spaces_beside_comments<'a>(f: &JsFormatter<'_, 'a>) -> DropsSpaces<'a> {
    f.context()
        .host_text()
        .map_or(DropsSpaces::Never, |host| DropsSpaces::BesideComments(host.part_kinds()))
}

/// The edges of `element`'s children, where a text is at one.
fn text_edges<'a>(element: &JSXElement<'a>) -> Option<(RawEdge, RawEdge)> {
    let edge = |child: Option<&JSXChild<'a>>, spaced: fn(&str) -> bool| match child {
        Some(JSXChild::Text(text)) if !text.value.trim_ascii().is_empty() => {
            if spaced(&text.value) { RawEdge::Spaced } else { RawEdge::Glued }
        }
        _ => RawEdge::Free,
    };
    let start =
        edge(element.children.first(), |text| text.starts_with(|c: char| c.is_ascii_whitespace()));
    let end =
        edge(element.children.last(), |text| text.ends_with(|c: char| c.is_ascii_whitespace()));
    (!matches!((start, end), (RawEdge::Free, RawEdge::Free))).then_some((start, end))
}

/// A `{" "}` is at an edge of `element`'s children (whitespace holding a line break aside):
/// printed flat, it would be a space of a text at that edge, which reads otherwise ([`text_edges`]).
fn has_space_expression_edge(element: &JSXElement<'_>, f: &JsFormatter<'_, '_>) -> bool {
    let breaks = |child: &&JSXChild<'_>| matches!(child, JSXChild::Text(text) if text.value.trim_ascii().is_empty() && text.value.contains(['\n', '\r']));
    let is_space = |child: Option<&JSXChild<'_>>| {
        matches!(child, Some(JSXChild::ExpressionContainer(container))
            if is_whitespace_jsx_expression(container, f.context().comments()))
    };
    is_space(element.children.iter().find(|child| !breaks(child)))
        || is_space(element.children.iter().rev().find(|child| !breaks(child)))
}

/// Writes `element`, where a text is at an edge of its children: its edges as written,
/// a text glued to a tag unbroken, one with whitespace broken (a line break renders the space); `false` for any other element.
pub fn write<'a, 'b>(
    element: &JSXElement<'a>,
    children: &'b AstNode<'b, 'a, ArenaVec<'a, JSXChild<'a>>>,
    opening: &impl Format<'a, JsFormatContext<'a>>,
    closing: &impl Format<'a, JsFormatContext<'a>>,
    f: &mut JsFormatter<'_, 'a>,
) -> bool {
    if !reads_raw_text(&element.opening_element.name, f) {
        return false;
    }
    let Some((start, end)) = text_edges(element) else { return false };
    // Before the children, which would take its comments
    let opening = opening.memoized();
    opening.inspect(f);
    let children = FormatJsxChildList::default()
        .with_options(JsxChildListLayout::Multiline)
        .fmt_children(children, f);
    let format_children = format_with(|f| children.fmt_unindented(f));
    write!(
        f,
        [group(&format_args!(
            opening,
            indent(&format_args!(start.line(), format_children)),
            end.line(),
            closing
        ))]
    );
    true
}

/// The start of the text that ends the host's page, whose `children` `parent` holds; the host moves a `<style>` after it away.
/// The host reads it as written, a line break before it included (`<b>a</b>⏎c` renders `a c` in Astro 7, but `ac` before another tag).
pub fn last_text_of_page(
    parent: &AstNodes<'_, '_>,
    children: &[JsxChild<'_, '_>],
    f: &JsFormatter<'_, '_>,
) -> Option<u32> {
    let AstNodes::JSXElement(element) = parent else { return None };
    if !host_markup::is_children(element, f) || !f.context().is_embedded_root(element.parent()) {
        return None;
    }
    let is_hoisted = |child: &JsxChild<'_, '_>| {
        matches!(child, JsxChild::NonText(child) if matches!(child.as_ref(), JSXChild::Element(element)
            if host_markup::is_hoisted(element, f)))
    };
    children
        .iter()
        .rev()
        .skip_while(|child| {
            !matches!(child, JsxChild::Word(_) | JsxChild::NonText(_)) || is_hoisted(child)
        })
        .map_while(|child| match child {
            JsxChild::Word(word) => Some(word.start()),
            _ => None,
        })
        .last()
}

/// `children`, split, of an element `parent` is: the whitespace of a text at an edge trimmed, which the element prints ([`write()`]),
/// not a `{" "}` there, which stays one; `true` where one is at an edge, so the children print on their lines.
pub fn trim_edges(
    parent: &AstNodes<'_, '_>,
    children: &mut Vec<JsxChild<'_, '_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let AstNodes::JSXElement(element) = parent else { return false };
    if !reads_raw_text(&element.opening_element.name, f) {
        return false;
    }
    if let Some((start, end)) = text_edges(element) {
        if matches!(end, RawEdge::Spaced) && matches!(children.last(), Some(JsxChild::Whitespace)) {
            children.pop();
        }
        if matches!(start, RawEdge::Spaced)
            && matches!(children.first(), Some(JsxChild::Whitespace))
        {
            children.remove(0);
        }
    }
    has_space_expression_edge(element, f)
}

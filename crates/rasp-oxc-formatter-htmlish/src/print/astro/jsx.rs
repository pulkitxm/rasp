//! Astro's `jsx` (its default `compressHTML`): the template laid out by JS as JSX, as `prettier-plugin-astro` prints it (Prettier's JSX printer).
//!
//! The template is written as one TSX element of the host's children (`JsInAstroExpression::MARKUP_CHILDREN`) and dispatched once,
//! its expressions' code in it as written; what JSX cannot hold is a markup hole this formats first ([`JsText::hole`]):
//! - a suppressed node, as in every mode
//! - an element: one whose content is no markup (`<script>`, `<style>`, `<pre>`, `<textarea>`, `is:raw`),
//!   one whose name JSX cannot read (as written), a doctype, a comment of its own line
//! - an attribute: one `prettier-ignore-attribute` names (as written), one `astro.allowShorthand` prints as a shorthand, as in every mode,
//!   one whose name JSX cannot read (`@click`), a shorthand (`{a}`), a template literal value, a value holding both quotes,
//!   a value HTML's printer formats (`style`, `on*`, `srcset`, `allow`) but a component's prop, as in every mode,
//!   and a sequence in an HTML element's value or a spread (`x={a, b}`), as written: parens would make it one of its call's arguments
//!
//! What JSX reads otherwise in a text is masked so that JS lays it out as the word it is, and prints as written ([`JsText::mask`]):
//! `{`, `}`, `<`, `>` as `_`, a comment in a line of text as one word of `_`.

use oxc_diagnostics::OxcDiagnostic;
use oxc_formatter_core::{
    builders::{expand_parent, group, host_frame, text},
    write,
};
use oxc_htmlish_parser::{
    Span,
    ast::{
        AstroElement, AstroExpressionKind, Attribute, AttributeKind, Element, EndTag, NodeId,
        NodeKind, Quote,
    },
};

use super::{
    AstroExpressionPosition, JsInAstroExpression, JsText, becomes_shorthand, is_ascii_identifier,
    markup_ir, spread_head, starts_with_markup_in_parens,
};
use crate::print::{HtmlishFormatter, attribute, end_with_content, format_ir, write_child};
use crate::tree::Tree;

/// Writes the host's children element around what `content` writes.
fn children<'a>(s: &mut JsText<'a>, content: impl FnOnce(&mut JsText<'a>)) {
    s.push("<");
    s.push(JsInAstroExpression::MARKUP_CHILDREN);
    s.push(">");
    content(s);
    s.push("</");
    s.push(JsInAstroExpression::MARKUP_CHILDREN);
    s.push(">");
}

/// Writes the template, the document's children after the first `skip` (the frontmatter, which `print::write_root` writes), laid out by JS as JSX;
/// as written with no dispatcher.
///
/// Code JS cannot parse fails the format (htmlish's AGENTS.md "Embedded languages", rule 2).
pub fn write_template<'a>(t: &'a Tree<'a>, skip: usize, f: &mut HtmlishFormatter<'_, 'a>) {
    let source = t.source();
    let kids = || t.children(NodeId::DOCUMENT).skip(skip);
    let (Some(first), Some(last)) = (kids().next(), t[NodeId::DOCUMENT].last_child) else { return };
    let from = t[first].prev.map_or(0, |id| t[id].span.end);
    #[expect(clippy::cast_possible_truncation, reason = "the source's offsets are `u32`")]
    let to = source.len() as u32;
    let part =
        JsInAstroExpression { position: AstroExpressionPosition::Markup, tailwind_classes: false };
    let mut s = JsText::new(source, f.allocator());
    children(&mut s, |s| list(t, None, kids(), from, to, s, f));
    match s.dispatch(part, f) {
        // The JS holds this host's markup at its holes (`host_part`)
        Ok(Some(ir)) => write!(f, group(&host_frame(&format_ir(ir)))),
        Ok(None) => write!(f, text(Span::new(start(t, first), end(t, last)).slice(source))),
        Err(err) => f.context_mut().set_syntax_error(err),
    }
}

/// Writes node `id` as written, a hole: an element whose name JSX cannot read, or with a comment beside it.
fn as_written<'a>(
    t: &'a Tree<'a>,
    id: NodeId,
    s: &mut JsText<'a>,
    f: &mut HtmlishFormatter<'_, 'a>,
) {
    let span = written(t, id);
    let ir = markup_ir(f, |f| write!(f, text(span.slice(t.source()))));
    s.element_hole(ir, span, t, id);
}

/// Writes node `id` as a markup hole, formatted by this.
fn hole<'a>(t: &'a Tree<'a>, id: NodeId, s: &mut JsText<'a>, f: &mut HtmlishFormatter<'_, 'a>) {
    let ir = markup_ir(f, |f| write_child(t, id, f));
    if matches!(t.kind(id), NodeKind::Comment(_)) {
        s.comment_hole(ir, written(t, id));
    } else if is_hoisted_style(t, id) {
        s.style_hole(ir, written(t, id));
    } else {
        s.element_hole(ir, written(t, id), t, id);
    }
}

/// A `<style>` the compiler takes out of the page, which it does not in an expression.
fn is_hoisted_style(t: &Tree<'_>, id: NodeId) -> bool {
    t.element(id).is_some_and(|el| {
        el.name.slice(t.source()) == "style"
            && el.end_tag.is_some()
            && !el.attributes.iter().any(|attribute| {
                matches!(attribute.name.slice(t.source()), "is:inline" | "set:html")
            })
            && !t.is_in_astro_expression(id)
    })
}

/// Node `id` as written: an unclosed element up to its content's end, trailing whitespace aside, as a suppressed node prints (`write_child`).
fn written(t: &Tree<'_>, id: NodeId) -> Span {
    let start = t[id].span.start;
    let raw = Span::new(start, end_with_content(t, id)).slice(t.source()).trim_ascii_end();
    #[expect(clippy::cast_possible_truncation, reason = "the source's offsets are `u32`")]
    Span::new(start, start + raw.len() as u32)
}

/// A text of `id` is white space to its compiler, and holds a character that is none in HTML.
fn holds_only_no_break_spaces(t: &Tree<'_>, id: NodeId) -> bool {
    t.chunks(id).any(|child| {
        let text = t[child].span.slice(t.source());
        t.is_text(child) && !text.trim_ascii().is_empty() && text.trim().is_empty()
    })
}

/// What `end` ignores after its name is comments alone, each ending before its `>`.
fn ignores_only_comments(end: EndTag, source: &str) -> bool {
    let Some(ignored) = end.ignored else { return true };
    let mut rest = Span::new(ignored.start, end.span.end - 1).slice(source).trim_ascii_start();
    while !rest.is_empty() {
        let after = match rest.strip_prefix("//") {
            Some(comment) => comment.split_once(['\r', '\n']),
            None => rest.strip_prefix("/*").and_then(|comment| comment.split_once("*/")),
        };
        let Some((_, after)) = after else { return false };
        rest = after.trim_ascii_start();
    }
    true
}

/// `</* c */p>`, `</ /* c */ p>` or `</p /* c */>`.
fn has_comment_beside_name(el: &Element<'_>, source: &str) -> bool {
    let is_written = |from: u32, to: u32| {
        from < to && !Span::new(from, to).slice(source).trim_ascii().is_empty()
    };
    is_written(el.start_tag.start + 1, el.name.start)
        || el.end_tag.is_some_and(|tag| {
            tag.ignored.is_some() || is_written(tag.span.start + 2, tag.name.start)
        })
}

fn node<'a>(t: &'a Tree<'a>, id: NodeId, s: &mut JsText<'a>, f: &mut HtmlishFormatter<'_, 'a>) {
    let source = t.source();
    // A suppressed node, as written (`<!-- prettier-ignore -->`, as in every mode)
    if t[id].suppressed {
        hole(t, id, s, f);
        return;
    }
    match t.kind(id) {
        NodeKind::Element(el) => {
            // The compiler of these rules reads no more than a name and comments in an end tag, and JSX has no place for it:
            // an end tag without its `>` takes in the next tag (`</span⏎<Icon name="a" />`)
            if let Some(end) = el.end_tag
                && let Some(ignored) = end.ignored
                && !ignores_only_comments(end, source)
            {
                f.context_mut().set_syntax_error(
                    OxcDiagnostic::error("Syntax error: expected `>` after the name of an end tag")
                        .with_label(oxc_span::Span::new(ignored.start, ignored.end)),
                );
                return;
            }
            if t[id].whitespace_sensitive() {
                hole(t, id, s, f);
                return;
            }
            let name = el.name.slice(source);
            // A name JSX cannot read, or with type arguments (`C<T>`): as written;
            // the host's children element's name too, which JS would print without its tags,
            // a tag with a comment beside its name, which is in no node,
            // and a component's content that a line break would take a no-break space from.
            // Not laid out then (the plugin formats it): JS telling the children element by its offset would lay it out
            if name != el.key
                || !jsx_element_name(name)
                || name == JsInAstroExpression::MARKUP_CHILDREN
                || has_comment_beside_name(el, source)
                || (el.astro == AstroElement::Component && holds_only_no_break_spaces(t, id))
            {
                as_written(t, id, s, f);
                return;
            }
            let written = written(t, id);
            s.anchor(written.start);
            s.push("<");
            s.push(name);
            let is_ignored = attribute::ignored_attribute(t, id);
            let shorthand = f.options().astro_allow_shorthand == Some(true);
            for attribute in &el.attributes {
                s.push(" ");
                // One JSX cannot read is a hole this writes (`@click="a"`, `{a}`, `` a=`b` ``, a comment),
                // and so is one this decides as in every mode: as written (`prettier-ignore-attribute`),
                // a shorthand (`astro.allowShorthand`)
                let ignored = is_ignored(attribute.name.slice(source));
                if ignored
                    || !attribute_reads_as_jsx(t, id, attribute)
                    || (shorthand && becomes_shorthand(t, attribute))
                {
                    let ir = markup_ir(f, |f| {
                        if ignored {
                            write!(f, text(attribute.span().slice(source)));
                        } else {
                            attribute::write_attribute(t, id, attribute, f);
                        }
                        if attribute::is_line_comment(attribute) {
                            write!(f, expand_parent());
                        }
                    });
                    s.attribute_hole(ir, attribute.span());
                    continue;
                }
                let attribute_name = attribute.name.slice(source);
                s.anchor(attribute.span().start);
                match (&attribute.kind, attribute.value) {
                    (AttributeKind::AstroExpression(expression), Some(_)) => {
                        s.push(attribute_name);
                        s.push("={");
                        code(t, *expression, s, f);
                        s.push("}");
                    }
                    (AttributeKind::AstroSpread(expression), _) => {
                        s.push("{");
                        code(t, *expression, s, f);
                        s.push("}");
                    }
                    (_, None) => s.push(attribute_name),
                    (_, Some(value)) => {
                        let value = value.span.slice(source);
                        // A class list as HTML's, but a component's prop, as written,
                        // and one JS's Tailwind sorter collapses (but under `preserveWhitespace`)
                        let js_sorts = attribute_name == "class"
                            && t.tailwind().is_some()
                            && attribute::sorts_classes(value);
                        let value = if attribute_name == "class"
                            && t.astro_element(id) != AstroElement::Component
                            && !js_sorts
                            && let Some(names) = attribute::class_names(f.allocator(), value)
                        {
                            names
                        } else {
                            value
                        };
                        let quote = if value.contains('"') { "'" } else { "\"" };
                        s.push(attribute_name);
                        s.push("=");
                        s.push(quote);
                        s.push(value);
                        s.push(quote);
                    }
                }
                s.anchor(attribute.span().end);
            }
            // A tag's form as written, as in every dialect, but a void element's `/>`
            if t[id].first_child.is_none()
                && ((!t[id].has_dangling_spaces && el.end_tag.is_none())
                    || (el.end_tag.is_some() && t[id].self_closing))
            {
                s.push(" />");
                s.anchor(written.end);
                return;
            }
            s.push(">");
            let to = t.end_tag_start(id).unwrap_or(t[id].span.end);
            if t[id].first_child.is_none() {
                if name == "slot" && has_whitespace(t, t.content_start(id), to) {
                    s.push(" ");
                } else {
                    gap(t, t.content_start(id), to, t[id].dangling_sensitive, s);
                }
            } else {
                list(t, Some(id), t.children(id), t.content_start(id), to, s, f);
            }
            s.push("</");
            s.push(el.key);
            s.push(">");
            s.anchor(written.end);
        }
        // `{`, `}`, `<`, `>`, which JSX reads as syntax, masked
        NodeKind::Text(_) => {
            s.anchor(start(t, id));
            s.mask(t.text(id).trim_ascii(), &['{', '}', '<', '>']);
            s.anchor(end(t, id));
        }
        // A comment of one line reads as a word in a text, as JSX's printer lays out one in `prettier-plugin-astro`
        NodeKind::Comment(_) if in_text(t, id) => s.mask_all(t[id].span),
        NodeKind::AstroExpression(_) if starts_with_markup_in_parens(t, id) => hole(t, id, s, f),
        // Markup up to the `}` too (`{<a/> && b}`, which Astro reads as children): its chunk JSX's children, in no tags
        NodeKind::AstroExpression(_) => {
            s.anchor(t[id].span.start);
            s.push("{");
            code(t, id, s, f);
            s.push("}");
            s.anchor(t[id].span.end);
        }
        _ => hole(t, id, s, f),
    }
}

/// Comment `id`, or a run of comments it is in, is between two texts with a line break and no other space beside it:
/// no space renders between the texts, and one would in one line (`a⏎<!-- c -->b`).
fn is_line_break_the_only_space(t: &Tree<'_>, id: NodeId) -> bool {
    /// A longer run is no part of a text.
    const LONGEST_RUN: usize = 16;
    let is_comment = |id: NodeId| matches!(t.kind(id), NodeKind::Comment(_));
    let mut first = id;
    let mut last = id;
    let mut length = 0;
    while let Some(prev) = t[first].prev.filter(|&prev| is_comment(prev)) {
        first = prev;
        length += 1;
        if length > LONGEST_RUN {
            return true;
        }
    }
    while let Some(next) = t[last].next.filter(|&next| is_comment(next)) {
        last = next;
        length += 1;
        if length > LONGEST_RUN {
            return true;
        }
    }
    let (Some(prev), Some(next)) = (t[first].prev, t[last].next) else { return false };
    if !t.is_text(prev) || !t.is_text(next) {
        return false;
    }
    let mut has_line_break = false;
    let mut from = prev;
    while from != next {
        let Some(to) = t[from].next else { return false };
        let gap = (end(t, from), start(t, to));
        if t.line_breaks(gap.0, gap.1) > 0 {
            has_line_break = true;
        } else if has_whitespace(t, gap.0, gap.1) {
            return false;
        }
        from = to;
    }
    has_line_break
}

/// `{" "}`.
fn is_space_expression(t: &Tree<'_>, id: NodeId) -> bool {
    matches!(t.kind(id), NodeKind::AstroExpression(expression)
        if matches!(expression.code.slice(t.source()).trim_ascii(), "\" \"" | "' '"))
}

/// The space between comment `id` and a tag of the component around it, which renders, and as a line break would not.
fn has_space_at_component_edge(t: &Tree<'_>, id: NodeId) -> bool {
    let item = &t[id];
    let Some(parent) =
        item.parent.filter(|&parent| t.astro_element(parent) == AstroElement::Component)
    else {
        return false;
    };
    let is_one_line = |from, to| t.line_breaks(from, to) == 0;
    (item.prev.is_none()
        && item.has_leading_spaces
        && is_one_line(t.content_start(parent), item.span.start))
        || (item.next.is_none()
            && item.has_trailing_spaces
            && t.end_tag_start(parent).is_some_and(|end| is_one_line(item.span.end, end)))
}

/// Comment `id` is on one line with a text next to it on that line (`a <!-- c --> b`).
fn in_text(t: &Tree<'_>, id: NodeId) -> bool {
    let span = t[id].span;
    let text_on_line = |neighbor: Option<NodeId>, before: bool| {
        neighbor.is_some_and(|other| {
            t.is_text(other) && {
                let (from, to) =
                    if before { (end(t, other), span.start) } else { (span.end, start(t, other)) };
                from <= to && t.line_breaks(from, to) == 0
            }
        })
    };
    t.line_breaks(span.start, span.end) == 0
        && !has_space_at_component_edge(t, id)
        && !is_line_break_the_only_space(t, id)
        && !t[id].prev.is_some_and(|prev| is_space_expression(t, prev))
        && !t[id].next.is_some_and(|next| is_space_expression(t, next))
        && (text_on_line(t[id].prev, true) || text_on_line(t[id].next, false))
}

/// An attribute of element `element` JSX reads as Astro does: a name JSX reads (`a`, `a-b`, `a:b`), and a string JSX can quote,
/// a `{}` value, or a spread.
fn attribute_reads_as_jsx(t: &Tree<'_>, element: NodeId, attribute: &Attribute<'_>) -> bool {
    let source = t.source();
    match &attribute.kind {
        // Not `a={/* c */}`, which JSX reads as no value, nor the shorthand `{a}`,
        // nor a sequence in an HTML element's call arguments (`$$addAttribute(a, b, "x")`), which parens would make one
        AttributeKind::AstroExpression(expression) => attribute.value.is_some_and(|value| {
            value.quote == Quote::Brace
                && jsx_name(attribute.name.slice(source))
                && !matches!(
                    t.kind(*expression),
                    NodeKind::AstroExpression(e) if e.kind == AstroExpressionKind::Empty
                )
                && (t.astro_element(element) == AstroElement::Component
                    || !top_level_comma(t, *expression))
        }),
        AttributeKind::AstroSpread(expression) => !top_level_comma(t, *expression),
        AttributeKind::Plain => {
            jsx_name(attribute.name.slice(source))
                && attribute.value.is_none_or(|value| {
                    let value = value.span.slice(source);
                    !(value.contains('"') && value.contains('\''))
                })
        }
        _ => false,
    }
}

/// An element's name JSX reads: `a`, `a-b`, `a:b`, `a.b.c` (of identifiers), a fragment's (empty).
fn jsx_element_name(name: &str) -> bool {
    if name.contains('.') {
        name.split('.').all(|part| is_ascii_identifier(part, false))
    } else {
        name.is_empty() || jsx_name(name)
    }
}

/// An attribute's name JSX reads: `a`, `a-b`, `a:b`.
fn jsx_name(name: &str) -> bool {
    let mut parts = name.split(':');
    let ok = |part: &str| is_ascii_identifier(part, true);
    parts.next().is_some_and(ok) && parts.next().is_none_or(ok) && parts.next().is_none()
}

/// The code of Astro expression `id`, its markup chunks written as JSX;
/// a sequence in parens, which JSX reads in none: only where it reads as one value (a child's, a prop's), a hole elsewhere (`attribute_reads_as_jsx`).
fn code<'a>(t: &'a Tree<'a>, id: NodeId, s: &mut JsText<'a>, f: &mut HtmlishFormatter<'_, 'a>) {
    let NodeKind::AstroExpression(expression) = t.kind(id) else { return };
    // A spread's `...`, and comments before it, as written
    if expression.spread {
        s.copy(spread_head(t, id));
    }
    let sequence = top_level_comma(t, id);
    if sequence {
        s.push("(");
    }
    let mut at = expression.code.start;
    for chunk in t.chunks(id) {
        let span = t[chunk].span;
        s.copy(Span::new(at, span.start));
        if let Some(only) = t[chunk].first_child.filter(|&only| t[only].next.is_none()) {
            node(t, only, s, f);
        } else {
            // Its roots in the host's children element, which prints no tags (no `<>`, which Astro reads as a `Fragment`)
            s.anchor(span.start);
            children(s, |s| list(t, None, t.children(chunk), span.start, span.end, s, f));
            s.anchor(span.end);
        }
        at = span.end;
    }
    s.copy(Span::new(at, expression.code.end));
    if sequence {
        s.push(")");
    }
}

/// Astro expression `id`'s code holds a `,` in no bracket, a sequence's (`a, b`).
fn top_level_comma(t: &Tree<'_>, id: NodeId) -> bool {
    matches!(
        t.kind(id),
        NodeKind::AstroExpression(e) if e.kind == AstroExpressionKind::Code { top_level_comma: true }
    )
}

/// `kids` of `parent` (none: the template's or an expression's roots), between `from` and `to`,
/// the whitespace between them as Astro's `jsx` reads it: a line break where it renders nothing, a space where it renders one.
fn list<'a>(
    t: &'a Tree<'a>,
    parent: Option<NodeId>,
    kids: impl Iterator<Item = NodeId>,
    from: u32,
    to: u32,
    s: &mut JsText<'a>,
    f: &mut HtmlishFormatter<'_, 'a>,
) {
    // A component's direct text reaches it as written (withastro/compiler-rs#216):
    // the whitespace around it, a line break or none included, as written
    let raw = parent.is_some_and(|parent| t.astro_element(parent) == AstroElement::Component);
    let is_text = |id: Option<NodeId>| id.is_some_and(|id| t.is_text(id));
    let mut prev: Option<NodeId> = None;
    for child in kids {
        let at = prev.map_or(from, |prev| end(t, prev));
        if raw && (is_text(prev) || is_text(Some(child))) {
            raw_gap(t, at, start(t, child), s);
        } else {
            gap(t, at, start(t, child), t[child].leading_sensitive, s);
        }
        node(t, child, s, f);
        prev = Some(child);
    }
    if let Some(last) = prev {
        let at = end(t, last);
        if raw && is_text(Some(last)) {
            raw_gap(t, at, to, s);
        } else if t.renders_trailing_space(last) && t.line_breaks(at, to) == 0 {
            // A space a chunk's text ends in, which JSX would write `{" "}`, no markup to Astro there: masked, part of the last word
            s.mask(Span::new(at, to).slice(t.source()), &[' ', '\t']);
        } else {
            gap(t, at, to, t[last].trailing_sensitive, s);
        }
    }
}

/// Whitespace a component reads as written (`JsxMarkup::reads_raw_text`), as written.
fn raw_gap(t: &Tree<'_>, from: u32, to: u32, s: &mut JsText<'_>) {
    s.push(&t.source()[from as usize..to as usize]);
}

fn has_whitespace(t: &Tree<'_>, from: u32, to: u32) -> bool {
    from < to && t.source()[from as usize..to as usize].bytes().any(|b| b.is_ascii_whitespace())
}

/// The whitespace in `from..to`, if any: a space where it renders one (`sensitive`, on one line), a line break where it renders nothing.
fn gap(t: &Tree<'_>, from: u32, to: u32, sensitive: bool, s: &mut JsText<'_>) {
    if !has_whitespace(t, from, to) {
        return;
    }
    // A blank line is kept, as JSX keeps one
    s.push(match t.line_breaks(from, to) {
        0 if sensitive => " ",
        0 | 1 => "\n",
        _ => "\n\n",
    });
}

fn start(t: &Tree<'_>, id: NodeId) -> u32 {
    match t.kind(id) {
        NodeKind::Text(text) => text.content.start,
        _ => t[id].span.start,
    }
}

fn end(t: &Tree<'_>, id: NodeId) -> u32 {
    match t.kind(id) {
        NodeKind::Text(text) => text.content.end,
        _ => t[id].span.end,
    }
}

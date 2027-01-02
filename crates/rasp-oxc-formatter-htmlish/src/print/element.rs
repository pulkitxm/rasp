//! Elements (and conditional comments): the tags around the children, or the content as written.

use std::ops::ControlFlow;

use oxc_formatter_core::{
    Format,
    builders::{
        dedent_to_root, exact_line_breaks, expand_parent, group, hard_line_break, if_group_breaks,
        indent, indent_if_group_breaks, soft_line_break, soft_line_break_or_space, space, text,
    },
    dispatch_fragment_ir, format_args, write,
};
use oxc_htmlish_parser::ast::{NodeId, NodeKind};

use super::{
    HtmlishFormatter,
    children::{has_leading_line_break, has_trailing_line_break, write_children},
    embed::{content_language, embedded_content},
    format_ir, format_with,
    tag::{
        closing_end_borrowed, closing_start_borrowed, closing_start_marker, closing_tag_suffix,
        opening_end_borrowed, opening_end_marker, opening_tag_prefix, write_closing_tag,
        write_opening_tag, written_closing_end_len,
    },
    text::{dedent_string, trim_preserving_indentation},
};
use crate::{
    HtmlishFormatOptions,
    context::HtmlishFormatContext,
    rules::TemplateExpressions,
    tree::{Display, Tree},
};

pub fn write_element<'a>(t: &'a Tree<'a>, id: NodeId, f: &mut HtmlishFormatter<'_, 'a>) {
    let item = &t[id];

    // A `<script>` / `<style>` body formatted in its language, tried before the layout around it:
    // one that does not format (`embeddedLanguageFormatting: off`, a syntax error) prints its lines dedented, as Prettier does
    let body = item.only_child().filter(|&child| item.script_like && t.is_text(child));
    let body_content = body.and_then(|child| embedded_content(t, id, t.text(child), f));
    if should_preserve_content(t, id) || (body.is_some() && keeps_indented_sass(t, id, f.options()))
    {
        let content = node_content(t, id);
        // A Vue block that is no markup (`<i18n lang="json">`): its content formatted in its language,
        // on lines of its own and not indented, as Prettier does
        let formatted = (t.is_non_html_sfc_block(id) && !item.self_closing)
            .then(|| content_language(t, id))
            .flatten()
            .and_then(|language| {
                let body = trim_preserving_indentation(content);
                let body = if language == "yaml" {
                    let start = content.trim_ascii_end().len() - body.len();
                    let kept = content[start..].trim_end_matches([' ', '\t']);
                    kept.strip_suffix('\n').unwrap_or(kept)
                } else {
                    body
                };
                dispatch_fragment_ir(f, language, body, None)
            });
        // The opening tag prints the borrowed prefix, once
        write!(f, group(&format_with(|f| write_opening_tag(t, id, f))));
        match formatted {
            Some(ir) if ir.is_empty() => {}
            Some(ir) => write!(f, [hard_line_break(), format_ir(ir), hard_line_break()]),
            None => write!(f, text(content)),
        }
        write_closing_tag(t, id, f);
        return;
    }

    let hug = item.only_child().is_some_and(|only| {
        t.is_interpolation(only)
            && !matches!(t.kind(only), NodeKind::AstroExpression(_))
            && t[only].glued_before()
            && t[only].glued_after()
    });
    // No attributes: the opening tag cannot break, so it needs a group only for `hug` to read its id
    let attr_group = hug || t.element(id).is_some_and(|el| !el.attributes.is_empty());
    let attr_group_id = f.state().group_id("htmlAttributes");
    let print_tag = |f: &mut HtmlishFormatter<'_, 'a>,
                     body: &dyn Format<'a, HtmlishFormatContext<'a>>| {
        write!(
            f,
            group(&format_with(|f| {
                if attr_group {
                    write!(
                        f,
                        group(&format_with(|f| write_opening_tag(t, id, f)))
                            .with_group_id(Some(attr_group_id))
                    );
                } else {
                    write_opening_tag(t, id, f);
                }
                write!(f, body);
                write_closing_tag(t, id, f);
            }))
        );
    };

    let (Some(first), Some(last)) = (item.first_child, item.last_child) else {
        let dangling = item.has_dangling_spaces && item.dangling_sensitive;
        print_tag(
            f,
            &format_with(|f| {
                if dangling {
                    write!(f, soft_line_break_or_space());
                }
            }),
        );
        return;
    };

    // Angular's `i18n`: the content as written in place of the children (DIVERGENCES.md#angular-i18n-content-as-written);
    // a line break only before a borrowed marker, which is outside the content (`⏎>text`, `text</span⏎>`).
    // The message ID hashes its text (whitespace included) and `{{ }}`, but a tag by its name only (`{$START_LINK}`),
    // so the whitespace inside its tags (`<a⏎>`, `<x⏎/>`) could be formatted without changing the ID.
    // It prints as written too: formatting it would split the content into its text, as written,
    // and its tags, printed as children are, with each part checked against `parseTemplate`'s message ID
    // (`{{ }}`, an ICU expression and an `i18n-x` value are placeholders or messages of their own)
    if t.keeps_angular_content(id) {
        let content = node_content(t, id);
        let opening = opening_end_borrowed(t, id).then_some(soft_line_break());
        // `<pre>` keeps `</pre>` whole, as its children do
        let closing = (!item.pre_like
            && (closing_start_borrowed(t, id) || item.borrows.last_child_closing_end))
            .then_some(
                // `<x />` as the children print it
                if item.borrows.last_child_closing_end && t[last].self_closing {
                    soft_line_break_or_space()
                } else {
                    soft_line_break()
                },
            );
        let hugs = item.only_child().is_some_and(|only| {
            (t.is_icu(only) || t.is_interpolation(only))
                && t[only].glued_before()
                && t[only].glued_after()
        });
        let breaks_tag = content.contains('\n') && !hugs;
        print_tag(
            f,
            &format_args!(
                indent(&format_args!(opening, text(content).without_expand_parent())),
                closing,
                breaks_tag.then_some(expand_parent())
            ),
        );
        if content.contains('\n') {
            write!(f, expand_parent());
        }
        return;
    }

    let keeps_glued_edge = t.keeps_glued_edge(id);
    let line_before = format_with(|f| {
        if keeps_glued_edge && t[first].glued_before() {
            return;
        }
        if t[first].has_leading_spaces && item.pre_like {
            // Astro's `<pre>⏎{x}`, the one whitespace a `pre`'s first child has (the tree's `children`): as written
            write!(f, dedent_to_root(&hard_line_break()));
        } else if hug {
            write!(f, if_group_breaks(&soft_line_break()).with_group_id(Some(attr_group_id)));
        } else if t[first].has_leading_spaces && t[first].leading_sensitive {
            write!(f, soft_line_break_or_space());
        } else if t.is_fragment(id) && t[first].glued_before() {
            // `<>` lends no `>` for a line break to go before
        } else if t.is_text(first) && item.pre_like {
            let content = &t.source()[t.content_start(id) as usize..];
            let after_line_break =
                content.strip_prefix("\r\n").or_else(|| content.strip_prefix(['\n', '\r']));
            let holds_reference = t.element(id).is_some_and(|el| el.ignores_first_lf)
                && is_line_break_reference(after_line_break.unwrap_or(content));
            let keeps_glued =
                (holds_reference || t.rules().keeps_pre_start) && after_line_break.is_none();
            if !keeps_glued && !opening_end_borrowed(t, id) {
                if holds_reference || t.rules().keeps_pre_start {
                    write!(f, dedent_to_root(&hard_line_break()));
                } else {
                    write!(f, dedent_to_root(&soft_line_break()));
                }
            }
        } else {
            write!(f, soft_line_break());
        }
    });

    let line_after = format_with(|f| {
        if (keeps_glued_edge || t.keeps_condition_content(last)) && t[last].glued_after() {
            return;
        }
        if closing_end_borrowed(t, id) {
            if item.script_like {
                // The body renders nothing, so its end tag takes its own line (DIVERGENCES.md#script-display-none)
                write!(f, soft_line_break());
            } else if t[last].has_trailing_spaces && t[last].trailing_sensitive {
                write!(f, space());
            }
        } else if item.pre_like && t[last].borrows.parent_closing_start {
            // `<pre>` whose last text prints `</pre`: a line break would be content
        } else if hug {
            write!(f, if_group_breaks(&soft_line_break()).with_group_id(Some(attr_group_id)));
        } else if t[last].has_trailing_spaces && t[last].trailing_sensitive {
            write!(f, soft_line_break_or_space());
        } else if t.is_fragment(id) && t[last].glued_after() && !item.borrows.last_child_closing_end
        {
            // Nor `</>` its `</`
        } else if t[last].ends_in_pre {
            // `<div><pre />⏎<b>x</b></div>`: the unclosed `pre` ends here, so a line break would be its content
            // (DIVERGENCES.md#pre-content-without-end-tag).
        } else if !ends_at_indentation(t, id, last, f.options()) {
            write!(f, soft_line_break());
        }
    });

    // Its comments glued to its edges, it has no items to break onto lines of their own (`<ul><!-- c --></ul>`)
    let glued_comments = item.glued_comments && t[first].leading_sensitive;
    let force_break = !glued_comments && force_break_children(t, id);
    let children = format_with(|f| {
        write!(f, line_before);
        if let Some(child) = body {
            write!(f, opening_tag_prefix(t, child));
            match &body_content {
                Some(content) => write!(f, content),
                None => write_dedented_lines(trim_preserving_indentation(t.text(child)), f),
            }
            write!(f, closing_tag_suffix(t, child));
        } else {
            write_children(t, id, force_break, f);
        }
    });
    print_tag(
        f,
        &format_with(|f| {
            if force_break || (!glued_comments && force_break_content(t, id)) {
                write!(f, expand_parent());
            }
            if hug {
                write!(f, indent_if_group_breaks(&children, attr_group_id));
            } else if item.script_like
                && t.is_sfc_block(id)
                && !f.options().vue_indent_script_and_style
            {
                write!(f, children);
            } else {
                write!(f, indent(&children));
            }
            write!(f, line_after);
        }),
    );
}

/// The last child is a comment or `pre` text ending in a line break plus exactly the element's indentation,
/// counted in the indent unit (DIVERGENCES.md#end-tag-indentation-as-printed):
/// the end tag already sits where it would be printed.
fn ends_at_indentation(
    t: &Tree<'_>,
    id: NodeId,
    last: NodeId,
    options: &HtmlishFormatOptions,
) -> bool {
    let value = match t.kind(last) {
        NodeKind::Comment(comment) => comment.content.slice(t.source()),
        NodeKind::Text(_) if t[id].pre_like => t[last].span.slice(t.source()),
        _ => return false,
    };
    let Some((_, tail)) = value.rsplit_once('\n') else { return false };
    let (unit, per_level) = if options.indent_style.is_tab() {
        (b'\t', 1)
    } else {
        (b' ', usize::from(options.indent_width.value()))
    };
    if !tail.bytes().all(|b| b == unit) {
        return false;
    }
    // The element's own indentation: one level per ancestor below the document (an Astro chunk's, at its code's)
    let mut depth = 0;
    let mut ancestor = t.parent(id);
    while !t.is_flow_root(ancestor) {
        depth += 1;
        ancestor = t.parent(ancestor);
    }
    tail.len() == per_level * depth
}

/// Children Prettier prints as written between the tags.
/// Only for Prettier's own cases, glued to the tags: no line break at the content's edges.
/// Content kept as written in an element otherwise formatted (Angular's `i18n`) prints in `write_element`'s own branch.
pub fn write_dedented_lines<'a>(value: &'a str, f: &mut HtmlishFormatter<'_, 'a>) {
    let mut breaks = 0;
    for line in dedent_string(value, f).split('\n').map(trim_line_end) {
        if line.is_empty() {
            breaks += 1;
            continue;
        }
        if breaks > 0 {
            write!(f, exact_line_breaks(breaks));
        }
        write!(f, text(line));
        breaks = 1;
    }
}

fn trim_line_end(line: &str) -> &str {
    let trimmed = line.trim_ascii_end();
    let slashes = trimmed.len() - trimmed.trim_end_matches('\\').len();
    let kept = usize::from(slashes % 2 == 1 && line[trimmed.len()..].starts_with([' ', '\t']));
    &line[..trimmed.len() + kept]
}

fn is_line_break_reference(content: &str) -> bool {
    let Some(digits) = content.strip_prefix("&#") else {
        return content.starts_with("&NewLine;");
    };
    let (digits, radix) = match digits.strip_prefix(['x', 'X']) {
        Some(digits) => (digits, 16),
        None => (digits, 10),
    };
    let end = digits.find(|c: char| !c.is_digit(radix)).unwrap_or(digits.len());
    u32::from_str_radix(&digits[..end], radix) == Ok(10)
}

fn should_preserve_content(t: &Tree<'_>, id: NodeId) -> bool {
    let item = &t[id];
    match t.kind(id) {
        // `<!--[if lt IE 9]><html><![endif]-->`: an unclosed element inside
        NodeKind::ConditionalComment(_) => t.keeps_condition_content(id),
        // `<pre>` with markup inside, a Vue block that is no markup, Astro's `is:raw`
        _ => {
            (item.pre_like
                && t.children(id)
                    .any(|child| !t.is_text_content(child) || t.chunks(child).next().is_some()))
                || item.raw
                || t.is_non_html_sfc_block(id)
                || t.holds_markdown(id)
                || has_markup_after_misread_text(t, id)
        }
    }
}

fn keeps_indented_sass(t: &Tree<'_>, id: NodeId, options: &HtmlishFormatOptions) -> bool {
    t.tag(id) == "style"
        && t.lang(id) == Some("sass")
        && (t.rules().template_expressions == TemplateExpressions::Astro
            || (t.is_sfc_block(id) && options.vue_indent_script_and_style))
}

/// The source between the tags, adjusted for markers the edges borrow.
fn node_content<'a>(t: &'a Tree<'a>, id: NodeId) -> &'a str {
    let item = &t[id];
    if item.self_closing {
        return "";
    }
    let mut start = t.content_start(id) as usize;
    // An unclosed element's content runs to where the parser closed it
    let mut end = t.end_tag_start(id).unwrap_or(item.span.end) as usize;
    if opening_end_borrowed(t, id) {
        start -= opening_end_marker(t, id).len();
    }
    if closing_start_borrowed(t, id) {
        end += closing_start_marker(t, id).len();
    } else if t[id].borrows.last_child_closing_end {
        let last = item.last_child.expect("borrowed by the last child");
        end -= if t[last].self_closing && !t.source()[..end].ends_with("/>") {
            ">".len()
        } else {
            written_closing_end_len(t, last)
        };
        if !t.is_unclosed(last) {
            // The whitespace before the marker is inside the last child's tag (`</a⏎>`, `<x />`), not content:
            // the line before the marker prints it, and kept as written, that line would add to it every pass
            // (as a suppressed node's source drops it too, `write_child`)
            return t.source()[start..end].trim_ascii_end();
        }
    }
    &t.source()[start..end]
}

/// Called only for a node with children, as is `force_break_content`.
fn force_break_children(t: &Tree<'_>, id: NodeId) -> bool {
    let item = &t[id];
    t.element(id).is_some()
        && (matches!(t.tag(id), "html" | "head" | "ul" | "ol" | "select")
            || item.display == Display::Table)
}

fn forces_break(t: &Tree<'_>, grandchild: NodeId) -> bool {
    if t.rules().template_expressions == TemplateExpressions::Astro {
        t.element(grandchild).is_some_and(|el| !el.name.is_empty())
    } else {
        !t.is_text(grandchild)
    }
}

/// The content of fragment `id` from its first misread text on ([`Tree::misread_text_in`]).
fn misread_content<'a>(t: &'a Tree<'a>, id: NodeId) -> Option<&'a str> {
    let last = t[id].last_child.filter(|_| t.is_fragment(id))?;
    let end = t[last].span.end;
    let start = t.misread_text_in(t.content_start(id), end)?;
    Some(&t.source()[start as usize..end as usize])
}

/// Markup after a misread text, which another line could hide or show, or a `</>` right after a text on a later line.
fn has_markup_after_misread_text(t: &Tree<'_>, id: NodeId) -> bool {
    misread_content(t, id).is_some_and(|content| {
        content.contains(['{', '<'])
            || (content.contains('\n')
                && t[id].last_child.is_some_and(|last| !t[last].has_trailing_spaces))
    })
}

/// As [`has_markup_after_misread_text`], for the texts of a page before its first tag, where no frontmatter is before them.
/// In a fragment there, a `</>` on the line of the text shows as text, and so does all else on that line.
pub(super) fn has_markup_after_misread_page_text(t: &Tree<'_>) -> bool {
    t.rules().misreads_quotes
        && first_misread_page_text(t, NodeId::DOCUMENT).break_value().flatten().is_some_and(
            |(start, parent)| {
                let rest = &t.source()[start as usize..];
                if parent == NodeId::DOCUMENT {
                    rest.contains(['{', '<'])
                } else {
                    rest.lines().next().is_some_and(|line| line.contains("</>"))
                }
            },
        )
}

/// The first misread text in `parent` and what it is in, `Break(None)` where a tag is before it.
fn first_misread_page_text(t: &Tree<'_>, parent: NodeId) -> ControlFlow<Option<(u32, NodeId)>> {
    t.children(parent).try_for_each(|id| {
        if t.is_fragment(id) {
            return first_misread_page_text(t, id);
        }
        let is_tag = t.element(id).is_some()
            || t.chunks(id).next().is_some()
            || matches!(t.kind(id), NodeKind::AstroFrontmatter(_));
        if is_tag {
            return ControlFlow::Break(None);
        }
        t.misread_start(id)
            .map_or(ControlFlow::Continue(()), |start| ControlFlow::Break(Some((start, parent))))
    })
}

/// The `</>` stands on a line after a misread text, and stays off its line.
fn hides_fragment_end(t: &Tree<'_>, id: NodeId) -> bool {
    t[id].last_child.is_some_and(|last| t[last].has_trailing_spaces)
        && misread_content(t, id).is_some()
}

fn force_break_content(t: &Tree<'_>, id: NodeId) -> bool {
    if hides_fragment_end(t, id) {
        return true;
    }
    let item = &t[id];
    if t.element(id).is_some()
        && (item.script_like
            || t.tag(id) == "body"
            || t.children(id)
                .filter(|&child| !t.is_icu(child))
                .any(|child| t.children(child).any(|grandchild| forces_break(t, grandchild))))
    {
        return true;
    }
    item.only_child().is_some_and(|only| {
        !t.is_text(only)
            && has_leading_line_break(t, only)
            && (!t[only].trailing_sensitive || has_trailing_line_break(t, only))
    })
}

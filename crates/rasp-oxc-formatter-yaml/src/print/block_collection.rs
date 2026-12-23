use crate::yaml_parser::ast::{BlockScalar, Content, Mapping, Sequence};
use oxc_formatter_core::{
    builders::{align, group},
    write,
};
use oxc_span::Span;

use crate::{
    comments::{
        container_end_comments_end, flush_container_end_comments, flush_leading_comments,
        gap_upper_bound, is_suppressed_last_before, pending_same_line_comment,
        write_blank_preserving_break, write_suppressed_entry, write_trailing_same_line_comment,
    },
    print::{
        YamlFormatter,
        block::{
            item_gap_anchor, last_descendant_block_scalar, last_item_content,
            write_suppressed_with_block,
        },
        column_of, format_with, mapping_item, to_span, write_node,
    },
};

/// Emits the separator between two block-collection items,
/// preserving a blank line from the source (Prettier's `printNextEmptyLine`).
/// The gap is measured up to the next pending comment when it precedes the item,
/// so a blank line in front of a leading comment is still preserved.
fn write_item_separator(prev_end: u32, next_start: u32, f: &mut YamlFormatter<'_, '_>) {
    let upper_bound = gap_upper_bound(next_start, f);
    write_blank_preserving_break(prev_end, upper_bound, f);
}

/// How an item's tail interacts with the comments that follow it.
#[derive(Clone, Copy, PartialEq)]
enum ItemTail {
    /// No block scalar: same-line trailing comment, then container end comments.
    Plain,
    /// The item ends in a block scalar at SOME depth, whose span consumes the trailing line breaks:
    /// a following own-line comment would LOOK same-line,
    /// and absorbing it onto the header would change the parsed value, skip the same-line check, still claim end comments.
    EndsInBlockScalar,
    /// The item's VALUE is a block scalar:
    /// it cannot own end comments either
    /// (Prettier's `shouldOwnEndComment` exclusion, an ancestor whose value is a collection still can);
    /// skip both, the comments fall through to the enclosing container or the next node's leading position.
    ValueIsBlockScalar,
}

/// Emits the previous item's same-line trailing comment and container end comments
/// (as far as its [`ItemTail`] allows), then the separator to the next item (when one follows).
///
/// `align_width` is forwarded to [`flush_container_end_comments`] (see its doc for the per-container value).
fn finish_previous_item(
    item_column: u32,
    align_width: u8,
    mut prev_end: u32,
    prev_tail: ItemTail,
    next_start: Option<u32>,
    f: &mut YamlFormatter<'_, '_>,
) {
    if prev_tail == ItemTail::Plain {
        write_trailing_same_line_comment(prev_end, &[], f);
    }
    if prev_tail != ItemTail::ValueIsBlockScalar {
        prev_end = flush_container_end_comments(
            item_column,
            align_width,
            prev_end,
            next_start.unwrap_or(u32::MAX),
            f,
        );
    }
    if let Some(next_start) = next_start {
        write_item_separator(prev_end, next_start, f);
    }
}

/// Writes an ignored item with all its lines.
///
/// Comments after a block scalar at its end belong to those lines and move with them:
/// at the column of [`flush_container_end_comments`] they could become text of the scalar.
/// Returns the position after them, if there are any.
fn write_suppressed_item(
    span: Span,
    last_block: Option<&BlockScalar>,
    item_column: u32,
    tail: ItemTail,
    f: &mut YamlFormatter<'_, '_>,
) -> Option<u32> {
    let end = (tail == ItemTail::EndsInBlockScalar)
        .then(|| container_end_comments_end(item_column, span.end, f))
        .flatten();
    let Some(end) = end else {
        write_suppressed_with_block(span, last_block, true, f);
        return None;
    };
    write_suppressed_entry(Span::new(span.start, end), false, f);
    let _ = f.context().comments().take_before(end);
    Some(end)
}

pub fn write_mapping<'a>(
    mapping: &'a Mapping<'a>,
    parent_tag_is_set: bool,
    f: &mut YamlFormatter<'_, 'a>,
) {
    // The value after `: ` sits 2 columns in, regardless of the tab width:
    // a comment further in could become text of a block scalar in it
    const EXPLICIT_VALUE_ALIGN: u8 = 2;

    let depth = f.context().collection_depth();
    depth.set(depth.get() + 1);
    let item_column = column_of(&f.context().source_text(), mapping.span.start);
    let align_width = f.options().indent_width.value();
    let mut end_align = align_width;
    let mut prev_end: Option<u32> = None;
    let mut prev_tail = ItemTail::Plain;
    for item in &mapping.children {
        let start = item.span.start;
        if let Some(prev_end) = prev_end {
            finish_previous_item(item_column, end_align, prev_end, prev_tail, Some(start), f);
        }
        let last_node = last_item_content(item);
        let last_block = last_node.and_then(last_descendant_block_scalar);
        prev_end = Some(item_gap_anchor(last_block, item.span.end, f));
        prev_tail = match last_node.map(|node| &node.content) {
            Some(Content::BlockLiteral(_) | Content::BlockFolded(_)) => {
                ItemTail::ValueIsBlockScalar
            }
            _ if last_block.is_some() => ItemTail::EndsInBlockScalar,
            _ => ItemTail::Plain,
        };
        end_align = if prev_tail == ItemTail::EndsInBlockScalar
            && mapping_item::may_print_explicit(item, f)
        {
            align_width.min(EXPLICIT_VALUE_ALIGN)
        } else {
            align_width
        };

        if is_suppressed_last_before(f, start) {
            if let Some(end) =
                write_suppressed_item(to_span(item.span), last_block, item_column, prev_tail, f)
            {
                prev_end = Some(end);
                prev_tail = ItemTail::Plain;
            }
            continue;
        }
        flush_leading_comments(start, f);
        let entry = format_with(|f| {
            mapping_item::write_mapping_item(
                item,
                parent_tag_is_set,
                mapping_item::FlowParent::No,
                f,
            );
        });
        write!(f, group(&entry));
    }
    if let Some(prev_end) = prev_end {
        finish_previous_item(item_column, end_align, prev_end, prev_tail, None, f);
    }
    let depth = f.context().collection_depth();
    depth.set(depth.get() - 1);
}

pub fn write_sequence<'a>(sequence: &'a Sequence<'a>, f: &mut YamlFormatter<'_, 'a>) {
    // Sequence item content sits `- ` (2 columns) in, regardless of the tab width
    const SEQ_CONTENT_ALIGN: u8 = 2;

    let depth = f.context().collection_depth();
    depth.set(depth.get() + 1);

    let item_column = column_of(&f.context().source_text(), sequence.span.start);
    let mut prev_end: Option<u32> = None;
    let mut prev_tail = ItemTail::Plain;
    for item in &sequence.children {
        if let Some(prev_end) = prev_end {
            finish_previous_item(
                item_column,
                SEQ_CONTENT_ALIGN,
                prev_end,
                prev_tail,
                Some(item.span.start),
                f,
            );
        }
        let last_block = item.content.as_deref().and_then(last_descendant_block_scalar);
        prev_end = Some(item_gap_anchor(last_block, item.span.end, f));
        prev_tail = match item.content.as_ref().map(|node| &node.content) {
            Some(Content::BlockLiteral(_) | Content::BlockFolded(_)) => {
                ItemTail::ValueIsBlockScalar
            }
            _ if last_block.is_some() => ItemTail::EndsInBlockScalar,
            _ => ItemTail::Plain,
        };

        if is_suppressed_last_before(f, item.span.start) {
            if let Some(end) =
                write_suppressed_item(to_span(item.span), last_block, item_column, prev_tail, f)
            {
                prev_end = Some(end);
                prev_tail = ItemTail::Plain;
            }
            continue;
        }
        flush_leading_comments(item.span.start, f);
        // The content-area space stays when something follows it:
        // the content, or a same-line comment (whose own line-suffix space makes it `-  # c`, two spaces).
        // For a bare null item don't leave it at the line end.
        if item.content.is_some() || pending_same_line_comment(item.span.end, f).is_some() {
            write!(f, "- ");
        } else {
            write!(f, "-");
        }
        if let Some(node) = &item.content {
            write!(f, align(SEQ_CONTENT_ALIGN, &format_with(|f| write_node(node, f))));
        }
    }
    if let Some(prev_end) = prev_end {
        finish_previous_item(item_column, SEQ_CONTENT_ALIGN, prev_end, prev_tail, None, f);
    }
    let depth = f.context().collection_depth();
    depth.set(depth.get() - 1);
}

use oxc_allocator::ArenaVec;
use oxc_ast::ast::*;
use oxc_span::GetSpan;

use crate::{
    ast_nodes::AstNode,
    format_args,
    formatter::{
        prelude::*,
        trivia::{FormatLeadingComments, FormatTrailingComments},
    },
    parentheses::NeedsParentheses,
    print::FormatWrite,
    utils::{
        typecast::{CommentHoist, outer_leading_comments_len},
        typescript::is_object_like_type,
    },
    write,
};

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSIntersectionType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        let content = format_with(|f| format_intersection_types(&self.types(), f));
        write!(f, [group(&content)]);
    }
}

// [Prettier applies]: https://github.com/prettier/prettier/blob/cd3e530c2e51fb8296c0fb7738a9afdd3a3a4410/src/language-js/print/type-annotation.js#L93-L120
//
// NOTE: The trailing `&` here vs union's leading `|` is a long-standing, undecided Prettier inconsistency
// (prettier#3986: the 2018 unifying PR was rejected as "current behavior is desired"; maintainers are split again as of 2025-12, no decision).
//
// `operatorPosition: "start"` resolves only the operator half,
// the chain still hangs off the first line instead of breaking after `=` into a full union-style member list.
//
// Planned (product decision, pending the union 3.8-stay decision in `union_type.rs`): unify this printer into the union layout.
// One member per line with leading `&`, object members treated like any other member (NO hug special case).
// Until that lands, this follows Prettier's current output.
fn format_intersection_types<'a>(
    node: &AstNode<'_, 'a, ArenaVec<'a, TSType<'a>>>,
    f: &mut JsFormatter<'_, 'a>,
) {
    let operator_leads_break = f.options().operator_position.is_start();
    let mut is_prev_object_like = false;
    let mut is_chain_indented = false;

    for (index, item) in node.iter().enumerate() {
        let is_object_like = is_object_like_type(item.as_ref());

        // always inline first element
        if index == 0 {
            write!(f, item);
        } else {
            let operand = union_operand(item.as_ref());
            let start = operand.map_or(item.span().start, |union| union.span.start);
            if !operator_leads_break && operand.is_some() {
                write_line_ending_comments(start, f);
            }
            // If no object is involved, go to the next line if it breaks
            if !(is_prev_object_like || is_object_like)
                || f.comments().has_leading_own_line_comment(start)
            {
                if operator_leads_break {
                    // The hoist keeps own-line comments own-line, like binary-like chains.
                    // NOTE: Prettier prints them behind `& `, losing that (and idempotency).
                    write!(
                        f,
                        soft_line_indent_or_space(&format_args!(
                            format_with(|f| write_hoisted_comments(&item, f)),
                            "&",
                            space(),
                            item
                        ))
                    );
                } else {
                    write!(f, [space(), "&", soft_line_indent_or_space(&item)]);
                }
            } else {
                write!(f, [space(), "&", space()]);

                if !is_prev_object_like || !is_object_like {
                    // indent if we move from object to non-object or vice versa, otherwise keep inline
                    is_chain_indented = index > 1;
                }

                if is_chain_indented {
                    write!(f, [indent(&item)]);
                } else {
                    write!(f, item);
                }
            }
        }

        is_prev_object_like = is_object_like;
    }
}

pub fn union_operand<'b, 'a>(ty: &'b TSType<'a>) -> Option<&'b TSUnionType<'a>> {
    match sole_member(ty) {
        TSType::TSUnionType(union) => Some(union),
        _ => None,
    }
}

fn sole_member<'b, 'a>(mut ty: &'b TSType<'a>) -> &'b TSType<'a> {
    loop {
        ty = match ty {
            TSType::TSUnionType(union) if union.types.len() == 1 => &union.types[0],
            TSType::TSIntersectionType(intersection) if intersection.types.len() == 1 => {
                &intersection.types[0]
            }
            _ => return ty,
        };
    }
}

/// Where the text printed for an operand ends: at its [`sole_member`],
/// or at a suppressed type around it, whose own text holds the comments behind the member.
/// Asked before the operand prints.
pub fn operand_end(ty: &TSType<'_>, f: &JsFormatter<'_, '_>) -> u32 {
    printed_operand(ty, f).span().end
}

/// Whether the operand prints as a union whose parentheses hold the comments behind its last member.
/// Asked before the operand prints.
pub fn operand_keeps_comments(ty: &TSType<'_>, f: &JsFormatter<'_, '_>) -> bool {
    let operand = printed_operand(ty, f);
    matches!(operand, TSType::TSUnionType(_)) && !f.comments().is_span_suppressed(operand.span())
}

fn printed_operand<'b, 'a>(mut ty: &'b TSType<'a>, f: &JsFormatter<'_, '_>) -> &'b TSType<'a> {
    while !f.comments().is_span_suppressed(ty.span()) {
        ty = match ty {
            TSType::TSUnionType(union) if union.types.len() == 1 => &union.types[0],
            TSType::TSIntersectionType(intersection) if intersection.types.len() == 1 => {
                &intersection.types[0]
            }
            _ => break,
        };
    }
    ty
}

fn write_line_ending_comments(start: u32, f: &mut JsFormatter<'_, '_>) {
    let comments = f.context().comments().comments_before(start);
    if comments.iter().any(|comment| f.comments().is_suppression_comment(comment)) {
        return;
    }
    let inline_len =
        comments.iter().position(Comment::preceded_by_newline).unwrap_or(comments.len());
    let len = comments[..inline_len]
        .iter()
        .rposition(|comment| {
            comment.followed_by_newline() && !f.comments().has_type_cast_tag(comment)
        })
        .map_or(0, |index| index + 1);
    write!(f, [FormatTrailingComments::TypeOperand(&comments[..len])]);
}

fn write_hoisted_comments<'a>(item: &AstNode<'_, 'a, TSType<'a>>, f: &mut JsFormatter<'_, 'a>) {
    let start = item.span().start;
    if !(matches!(item.as_ref(), TSType::TSUnionType(_)) && item.needs_parentheses(f)) {
        write!(f, [format_hoisted_leading_comments(item.span())]);
        return;
    }
    let comments = f.context().comments().comments_before(start);
    let outside =
        &comments[..outer_leading_comments_len(comments, start, CommentHoist::LineEnding, f)];
    if outside.iter().any(Comment::followed_by_newline) {
        write!(f, [FormatLeadingComments::Comments(outside)]);
    }
}

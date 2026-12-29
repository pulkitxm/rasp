use oxc_allocator::ArenaVec;
use oxc_ast::ast::*;
use oxc_formatter_core::SourceText;
use oxc_span::GetSpan;

use crate::{
    ast_nodes::{AstNode, AstNodeKind, AstNodes},
    format_args,
    formatter::{
        Comments, JsFormatter,
        prelude::*,
        trivia::{
            FormatLeadingComments, FormatTrailingComments, is_alignable_block_comment,
            is_jsdoc_comment,
        },
    },
    parentheses::{NeedsParentheses, effective_parent, suppressed_type_needs_parentheses},
    print::{FormatWrite, printed_member, union_operand},
    utils::{
        format_node_without_trailing_comments::{
            FormatNodeWithoutTrailingComments, format_content_without_comments_after,
        },
        suppressed::write_suppressed_expression,
        typecast::{CommentHoist, line_end_len, outer_leading_comments_len},
    },
    write,
};

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSUnionType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        // A suppression comment on the line of the union covers the whole union, decided by the generated `fmt`.
        // On a line of its own in front of the union it covers the first member, like Prettier;
        // one inside, after a `|`, covers that member (`format_union_types`).
        if wraps_one_union(self) {
            return format_union_types(&self.types(), Span::default(), true, f);
        }
        let types = self.types();
        let is_first_suppressed = f.comments().has_suppressions()
            && leading_comments(self, f)
                .iter()
                // In front of the `=` or the `as`: `type A⏎// c⏎= B | C`
                .chain(f.comments().comments_before_iter(self.span.start))
                .any(|comment| {
                    f.comments().is_suppression_comment(comment) && comment.preceded_by_newline()
                });
        let suppressed_first = types
            .first()
            .filter(|_| is_first_suppressed)
            .map_or_else(Span::default, |first| first.span());
        let union_type_at_top = outermost_union(self);
        let parent = effective_parent(union_type_at_top.parent());
        let is_alias_level =
            matches!(union_type_at_top.parent(), AstNodes::TSTypeAliasDeclaration(_));
        // The comments left to print. The ones from the tree (`first_member_comments`) decide the layout only:
        // they can hold one that a parent printed already, as in `A & (/* a */ /** @type {c} */ B | C)`.
        let pending = f.context().comments().comments_before(self.span.start);
        // ```ts
        // {
        //   a: string
        // } | null | void
        // ```
        // should be inlined and not be printed in the multi-line variant
        let hugs =
            if is_alias_level { alias_union_hugs(self, f) } else { should_hug_type(self, f) };
        let is_lone_nested_conditional = pending.is_empty()
            && matches!(self.types.as_slice(), [TSType::TSConditionalType(_)])
            && matches!(parent, AstNodes::TSConditionalType(_));
        if hugs || is_lone_nested_conditional {
            return format_union_types(&self.types(), suppressed_first, true, f);
        }

        // If we encounter a leading comment when navigating up the chain,
        // we consider the current union type as having leading comments.
        // For a single plain member at the alias level,
        // also collect comments between `|` and the member (see `alias_union_hugs`).
        // A suppression comment there covers the member (`= | /* c */ A`);
        // one before the union never reaches here (the generated `fmt` printed the union verbatim).
        let (leading_comments, suppressed_node_span) =
            if is_alias_level && let Some(member) = single_plain_member(self) {
                let comments = f.context().comments().comments_before(member.span().start);
                let is_suppressed = f.comments().has_suppression_in(comments);
                (comments, if is_suppressed { member.span() } else { Span::default() })
            } else {
                (pending, suppressed_first)
            };
        // Where leading comments print relative to the synthesized leading `|`:
        // comments go behind it, one canonical form regardless of the source shape.
        // ```ts
        // type X = /* c */ A | B_Long;
        // // also
        // type X = | /* c */ A | B_Long;
        // // also
        // type X =
        //   /* c */ A
        //   | B_Long;
        //
        // // will be
        // type X =
        //   | /* c */ A
        //   | B_Long;
        // ```
        // NOTE: Prettier keeps the comment before the `|` for nested single-member paren sources (`| (/* c */ | A ...`),
        // yet reformats that own output into the canonical form above;
        // we normalize directly to the fixed point.
        //
        // Only comments up to the last one that ENDS its source line (or itself spans several lines) stay before the `|`:
        // moving one would force a break between the `|` and its member.
        // ```ts
        // type X = /* c */
        //   A | B_Long;
        //
        // // will be
        // type X =
        //   /* c */
        //   A | B_Long;
        // ```
        // This also keeps own-line comments own-line, and line comments harmless (`| // c` would swallow the member).
        // Then a `@type` / `@satisfies` or suppression comment, one with a `(` or `=` behind it,
        // and every comment of a conditional type's operand but the ones right behind a `(` stay before the `|` too (`first_member_comments`).
        //
        // The guard is about the printed `|`.
        // A single plain member prints no operator, so a line-ending BLOCK comment there inlines with the member instead
        // (`= | /* c */\n'A'` gives `= /* c */ 'A'`, matching Prettier).
        // The sibling rule for the formatter-added `(` is `format_outer_leading_comments_and_open_paren`,
        // keyed on the source `(` instead.
        let comment_info = LeadingCommentsInfo::from_comments(leading_comments, f.source_text());
        // The inline ones stay unprinted for the first member's own leading pass,
        // inside its `align(2)` like every other member's.
        // One of several lines leads the whole union, or it would push the first member away from the others.
        let before_pipe_comments = if is_alias_level && single_plain_member(self).is_some() {
            if comment_info.has_end_of_line_comment { leading_comments } else { &[][..] }
        } else if leading_comments.iter().any(Comment::is_multiline_block) {
            leading_comments
        } else {
            comments_before_first_pipe(self, leading_comments, f)
        };

        // A `?`/`:` branch hugs the operator, like conditional expressions do:
        // its first `|`, or its leading comments, print right behind it,
        // with no break before and no union indent on top of the conditional's alignment
        // (the content must sit one level under `?`)
        // ```ts
        // type T = X extends Y
        //   ? | A
        //     | B
        //   : Z;
        // type T = X extends Y
        //   ? /** c */
        //     A | B
        //   : Z;
        // ```
        let is_conditional_branch = match parent {
            AstNodes::TSConditionalType(conditional) => {
                let span = union_type_at_top.span();
                conditional.true_type.span().contains_inclusive(span)
                    || conditional.false_type.span().contains_inclusive(span)
            }
            _ => false,
        };

        let opens_paren_on_break = f.options().experimental_ternaries
            && matches!(
                parent,
                AstNodes::TSConditionalType(conditional)
                    if conditional.extends_type.span().contains_inclusive(union_type_at_top.span())
            );

        let should_indent = {
            // These parents have indent for their content, so we don't need to indent here
            match parent {
                AstNodes::TSTypeAliasDeclaration(alias) => {
                    should_indent_alias_union(alias, comment_info, f)
                }
                // The cast site leaves the after-operator comments to this printer
                // and breaks + indents itself only for a riding line comment before the operator
                // (`as_or_satisfies_expression.rs`), printed by now.
                AstNodes::TSAsExpression(cast) => {
                    f.comments().printed_line_comment_after(cast.expression.span().end).is_none()
                }
                AstNodes::TSSatisfiesExpression(cast) => {
                    f.comments().printed_line_comment_after(cast.expression.span().end).is_none()
                }
                AstNodes::TSTypeAssertion(_)
                | AstNodes::TSTupleType(_)
                | AstNodes::TSTypeParameterInstantiation(_) => false,
                AstNodes::TSConditionalType(_) => !is_conditional_branch,
                _ => true,
            }
        };

        let needs_parentheses = self.needs_parentheses(f);
        let leading_soft_line_break_or_space =
            should_indent && (needs_parentheses || before_pipe_comments.is_empty());
        let types = format_with(|f| {
            if types.len() > 1 {
                write!(f, [if_group_breaks(&format_args!(token("|"), space()))]);
            }

            format_union_types(&types, suppressed_node_span, false, f);
        });

        let content = format_with(|f| {
            // it is necessary to add parentheses for unions in intersections
            // ```ts
            // type Some = B & (C | A) & D
            // ```
            if needs_parentheses {
                let trailing_comments = format_with(|f| {
                    let comments = comments_inside_parentheses(self, parent, f);
                    FormatTrailingComments::TypeOperand(comments).fmt(f);
                });
                return write!(
                    f,
                    [
                        indent(&format_args!(
                            leading_soft_line_break_or_space.then(soft_line_break),
                            FormatLeadingComments::Comments(before_pipe_comments),
                            format_with(|f| {
                                if f.options().expand_broken_unions {
                                    write!(f, [types]);
                                } else {
                                    write!(f, [group(&types)]);
                                }
                            }),
                            trailing_comments
                        )),
                        soft_line_break()
                    ]
                );
            }

            let is_inside_complex_tuple_type = match parent {
                AstNodes::TSTupleType(tuple) => tuple.element_types().len() > 1,
                _ => false,
            };

            if is_inside_complex_tuple_type {
                write!(
                    f,
                    [
                        indent(&format_args!(
                            if_group_breaks(&format_args!(token("("), soft_line_break())),
                            types
                        )),
                        soft_line_break(),
                        if_group_breaks(&token(")"))
                    ]
                );
            } else {
                write!(f, [types]);
            }
        });

        let leads_with_line = leading_soft_line_break_or_space && !needs_parentheses;
        let follows_bracket = match parent {
            AstNodes::TSIndexedAccessType(_) | AstNodes::TSTemplateLiteralType(_) => true,
            AstNodes::TSConditionalType(conditional) => {
                conditional.check_type.span().contains_inclusive(union_type_at_top.span())
                    && conditional.needs_parentheses(f)
            }
            _ => false,
        };
        let format_inner_content = format_with(|f| {
            if needs_parentheses {
                write!(f, [group(&content)]);
                return;
            }
            let only_type = union_type_at_top.types.len() == 1;
            let has_own_line_comment = comment_info.has_own_line_comment
                || (should_indent && before_pipe_comments.iter().any(Comment::is_multiline_block))
                || (matches!(parent, AstNodes::TSTypeAnnotation(_) | AstNodes::TSMappedType(_))
                    && comment_info.has_end_of_line_comment)
                || (matches!(parent, AstNodes::TSTypeAliasDeclaration(_))
                    && comment_info.has_line_ending_trailing_non_jsdoc_block_comment);
            // An own-line leading comment breaks BEFORE itself and stays above the first member
            // ```ts
            // type A =
            //   /* c */
            //   | A
            //   | B;
            // ```
            // breaking after instead would hoist the comment onto the `=` line
            // (`type A = /* c */`), which is not own-line anymore and not idempotent.
            // Conditional branches hug instead (no break, see `is_conditional_branch`).
            let breaks_before_comments = (has_own_line_comment
                || (comment_info.has_end_of_line_comment && only_type)
                || (should_indent && !is_alias_level && !before_pipe_comments.is_empty()))
                && !is_conditional_branch;
            write!(
                f,
                [
                    breaks_before_comments.then(soft_line_break),
                    FormatLeadingComments::Comments(before_pipe_comments),
                    (leads_with_line && follows_bracket).then(soft_line_break),
                    (leads_with_line && opens_paren_on_break).then(exact_soft_line_break),
                    (leads_with_line && !follows_bracket && !opens_paren_on_break)
                        .then(soft_line_break_or_space),
                ]
            );
            if f.options().expand_broken_unions && before_pipe_comments.is_empty() {
                write!(f, [content]);
            } else {
                write!(f, [group(&content)]);
            }
        });

        if should_indent && !needs_parentheses {
            let should_expand = is_extends_type_before_line_comment(union_type_at_top, f);
            write!(f, [group(&indent(&format_inner_content)).should_expand(should_expand)]);
        } else {
            write!(f, [group(&format_inner_content)]);
        }
    }
}

fn comments_inside_parentheses<'a>(
    union: &AstNode<'_, 'a, TSUnionType<'a>>,
    parent: &AstNodes<'_, 'a>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let end = union.span().end;
    let comments = f.context().comments();
    let inside = match effective_parent(parent) {
        AstNodes::TSUnionType(_) | AstNodes::TSIntersectionType(_) => return &[],
        AstNodes::TSArrayType(_) | AstNodes::TSIndexedAccessType(_) => {
            // One in the parentheses of the last member can still be left to print
            let start = comments.first_unprinted_span().map_or(end, |next| end.min(next.start));
            comments.comments_before_character(start, b'[')
        }
        AstNodes::TSOptionalType(_) => {
            let start = comments.first_unprinted_span().map_or(end, |next| end.min(next.start));
            comments.comments_before_character(start, b'?')
        }
        _ => comments.comments_before(last_closing_paren(union, f)),
    };
    if comments.has_suppression_in(inside) {
        return &[];
    }
    inside
}

fn last_closing_paren(union: &AstNode<'_, '_, TSUnionType<'_>>, f: &JsFormatter<'_, '_>) -> u32 {
    let mut end = union.span.end;
    let mut parent = union.parent();
    loop {
        parent = match parent {
            AstNodes::TSUnionType(wrapper) if wrapper.types.len() <= 1 => {
                end = wrapper.span.end;
                wrapper.parent()
            }
            AstNodes::TSIntersectionType(wrapper) if wrapper.types.len() <= 1 => {
                end = wrapper.span.end;
                wrapper.parent()
            }
            _ => break,
        };
    }
    f.comments().closing_paren_after(end, is_before_bracket_or_question_mark(parent)).unwrap_or(end)
}

fn is_before_bracket_or_question_mark(parent: &AstNodes<'_, '_>) -> bool {
    matches!(
        parent,
        AstNodes::TSArrayType(_) | AstNodes::TSIndexedAccessType(_) | AstNodes::TSOptionalType(_)
    )
}

fn is_extends_type_before_line_comment<'a>(
    union: &AstNode<'_, 'a, TSUnionType<'a>>,
    f: &JsFormatter<'_, 'a>,
) -> bool {
    let AstNodes::TSConditionalType(conditional) = union.parent() else {
        return false;
    };
    let end = union.span().end;
    conditional.extends_type.span() == union.span()
        && f.comments()
            .all_comments_in_range(end, conditional.true_type.span().start)
            .take_while(|comment| {
                !f.source_text().contains_newline_between(end, comment.span.start)
            })
            .any(Comment::is_line)
}

pub fn up_to_last_line_ending_comment(comments: &[Comment]) -> &[Comment] {
    let end = comments.iter().rposition(Comment::followed_by_newline).map_or(0, |last| last + 1);
    &comments[..end]
}

#[derive(Clone, Copy, Debug, Default)]
struct LeadingCommentsInfo {
    has_own_line_comment: bool,
    has_end_of_line_comment: bool,
    has_line_ending_trailing_non_jsdoc_block_comment: bool,
    has_line_ending_trailing_jsdoc_comment: bool,
    has_alignable_block_comment: bool,
}

impl LeadingCommentsInfo {
    fn from_comments(comments: &[Comment], source_text: SourceText) -> Self {
        let mut info = Self::default();
        for comment in comments {
            info.has_alignable_block_comment |= is_alignable_block_comment(comment, source_text);
            info.has_own_line_comment |= comment.preceded_by_newline();
            info.has_end_of_line_comment |= comment.followed_by_newline();
            info.has_line_ending_trailing_non_jsdoc_block_comment |= comment.is_block()
                && !comment.preceded_by_newline()
                && comment.followed_by_newline()
                && !is_jsdoc_comment(comment);
            info.has_line_ending_trailing_jsdoc_comment |=
                is_line_ending_trailing_jsdoc_comment(comment);
        }
        info
    }
}

fn comments_before_first_pipe<'c>(
    node: &AstNode<'_, '_, TSUnionType<'_>>,
    pending: &'c [Comment],
    f: &JsFormatter<'_, '_>,
) -> &'c [Comment] {
    let first_member = first_member_comments(node, f);
    if first_member.is_empty()
        && !pending
            .iter()
            .any(|comment| comment.followed_by_newline() || comment.is_multiline_block())
        && leading_comments(node, f).is_empty()
    {
        return &[];
    }
    let after_multi_line =
        first_member.iter().rposition(Comment::is_multiline_block).map_or(0, |index| index + 1);
    &pending[..pending.len().saturating_sub(first_member.len() - after_multi_line)]
}

fn first_member_comments<'a>(
    node: &AstNode<'_, '_, TSUnionType<'_>>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let leading = unhoisted_leading_comments(node, f);
    if !leading.iter().any(Comment::followed_by_newline) {
        return leading;
    }
    let (before, inline) =
        leading.split_at(leading.len() - trailing_inline_len(leading, node.span.start, f));
    if matches!(outermost_union(node).parent(), AstNodes::TSConditionalType(_))
        && !follows_paren_on_its_line(before, inline, f)
    {
        return &[];
    }
    inline
}

fn follows_paren_on_its_line(
    before: &[Comment],
    inline: &[Comment],
    f: &JsFormatter<'_, '_>,
) -> bool {
    before.last().zip(inline.first()).is_some_and(|(previous, first)| {
        !first.preceded_by_newline()
            && f.source_text().bytes_contain(previous.span.end, first.span.start, b'(')
    })
}

fn unhoisted_leading_comments<'a>(
    node: &AstNode<'_, '_, TSUnionType<'_>>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let mut leading = leading_comments(node, f);
    if node.needs_parentheses(f) {
        if follows_a_member(node) {
            leading =
                &leading[comments_before_member_pipe_len(leading, node.span.start, true, f)..];
        }
        let hoist = comment_hoist(node, f);
        leading = &leading[outer_leading_comments_len(leading, node.span.start, hoist, f)..];
    }
    leading
}

/// Find the head of the nested union type chain.
/// ```js
/// type Foo = | (| (A | B))
///                  ^^^^^
/// ```
/// If the current union type is `A | B`
/// - `A | B` is the inner union type of `| (A | B)`
/// - `| (A | B)` is the inner union type of `| (| (A | B))`
///
/// So the head of the current nested union type chain is `| (| (A | B))`.
fn outermost_union<'b, 'a>(
    node: &'b AstNode<'b, 'a, TSUnionType<'a>>,
) -> &'b AstNode<'b, 'a, TSUnionType<'a>> {
    let mut outermost = node;
    while let AstNodes::TSUnionType(parent) = outermost.parent()
        && parent.types.len() == 1
    {
        outermost = parent;
    }
    outermost
}

fn follows_a_member(node: &AstNode<'_, '_, TSUnionType<'_>>) -> bool {
    matches!(node.parent(), AstNodes::TSUnionType(parent)
        if parent.types.first().is_some_and(|first| first.span() != node.span))
}

fn comments_before_member_pipe_len(
    comments: &[Comment],
    start: u32,
    keeps_parentheses: bool,
    f: &JsFormatter<'_, '_>,
) -> usize {
    let len = if keeps_parentheses {
        let outside_len = outer_leading_comments_len(comments, start, CommentHoist::OwnLine, f);
        comments
            .iter()
            .rposition(|comment| goes_before_member_pipe(comment, f))
            .map_or(outside_len, |index| outside_len.max(line_end_len(comments, index, f)))
    } else {
        comments.len()
    };
    let casts = comments[..len].iter().rev().take_while(|comment| {
        !(comment.preceded_by_newline() && comment.followed_by_newline())
            && f.comments().has_type_cast_tag(comment)
    });
    len - casts.count()
}

fn goes_before_member_pipe(comment: &Comment, f: &JsFormatter<'_, '_>) -> bool {
    comment.followed_by_newline()
        || (comment.preceded_by_newline() && !f.comments().has_type_cast_tag(comment))
}

pub fn trailing_inline_len(comments: &[Comment], start: u32, f: &JsFormatter<'_, '_>) -> usize {
    let mut gap_end = start;
    comments
        .iter()
        .rev()
        .take_while(|comment| {
            let is_inline = comment.kind == CommentKind::SingleLineBlock
                && f.source_text()
                    .all_bytes_match(comment.span.end, gap_end, |b| matches!(b, b' ' | b'\t'))
                && !f.comments().has_type_cast_tag(comment)
                && !f.comments().is_suppression_comment(comment);
            gap_end = comment.span.start;
            is_inline
        })
        .count()
}

/// A trailing (same-line start) jsdoc comment that ends its source line;
/// NOT own-line (that vocabulary means preceded by a newline, see `formatter/trivia.rs`)
pub fn is_line_ending_trailing_jsdoc_comment(comment: &Comment) -> bool {
    is_jsdoc_comment(comment) && !comment.preceded_by_newline() && comment.followed_by_newline()
}

pub fn should_hug_type(node: &AstNode<'_, '_, TSUnionType<'_>>, f: &JsFormatter<'_, '_>) -> bool {
    if node.types.len() == 1 {
        return true;
    }

    if !hugs_by_its_members(node, f) {
        return false;
    }

    // `/* comment */ { a: string } | null`
    //  ^^^^^^^^^^^^^
    // A single-line block comment right before the first member is that member's like any other member comment,
    // so we should not hug (`unhoisted_leading_comments`).
    // A suppressed union prints verbatim, and keeps its layout.
    let ends_in_inline_comment =
        unhoisted_leading_comments(node, f).last().is_some_and(|comment| {
            comment.kind == CommentKind::SingleLineBlock && !comment.followed_by_newline()
        });
    if ends_in_inline_comment && !is_suppressed(node, f) {
        return false;
    }

    if !node.needs_parentheses(f) {
        return true;
    }
    let mut comments =
        f.comments().all_comments_in_range(node.span.end, last_closing_paren(node, f)).peekable();
    let Some(first) = comments.peek() else {
        return true;
    };
    if is_operand(node) {
        return false;
    }
    !is_before_bracket_or_question_mark(effective_parent(node.parent()))
        || first.preceded_by_newline()
        || !comments.any(Comment::is_multiline_block)
}

fn hugs_by_its_members(union: &AstNode<'_, '_, TSUnionType<'_>>, f: &JsFormatter<'_, '_>) -> bool {
    let types = &union.types;
    let has_object_type =
        types.iter().any(|t| matches!(t, TSType::TSTypeLiteral(_) | TSType::TSTypeReference(_)));
    let void_count = types
        .iter()
        .filter(|t| matches!(t, TSType::TSVoidKeyword(_) | TSType::TSNullKeyword(_)))
        .count();
    if !has_object_type || types.len() - 1 != void_count {
        return false;
    }

    // `{ a: string } /* comment */ | null | /* comment */ */ undefined`
    //                ^^^^^^^^^^^^           ^^^^^^^^^^^^
    // Check whether there are comments between the types, if so, we should not hug
    let mut start = union.span.start;
    for t in types {
        if f.comments().has_any_comment_in_range(start, t.span().start) {
            return false;
        }
        start = t.span().end;
    }

    // `({ a: string } | null // comment⏎)[]`
    let is_member = matches!(
        union.parent(),
        AstNodes::TSArrayType(_) | AstNodes::TSUnionType(_) | AstNodes::TSIntersectionType(_)
    );
    !(is_member
        && union.needs_parentheses(f)
        && f.comments().has_comment_ending_line_in_parentheses(union.span.end))
}

pub fn comment_hoist(
    union: &AstNode<'_, '_, TSUnionType<'_>>,
    f: &JsFormatter<'_, '_>,
) -> CommentHoist {
    match effective_parent(union.parent()) {
        AstNodes::TSUnionType(parent) => member_comment_hoist(&parent.types, union.span),
        AstNodes::TSIntersectionType(_) => CommentHoist::LineEnding,
        _ if hugs_by_its_members(union, f) => CommentHoist::LineEnding,
        _ => CommentHoist::Nothing,
    }
}

fn member_comment_hoist(members: &[TSType<'_>], member: Span) -> CommentHoist {
    if members.first().is_some_and(|first| first.span() == member) {
        CommentHoist::LineEnding
    } else {
        CommentHoist::OwnLine
    }
}

fn is_operand(union: &AstNode<'_, '_, TSUnionType<'_>>) -> bool {
    matches!(
        effective_parent(union.parent()),
        AstNodes::TSUnionType(_) | AstNodes::TSIntersectionType(_)
    )
}

/// The union's leading comments, derived from the tree (no cursor), so a layout decision gets the same answer before and after printing:
/// the run of comments right before it, only trivia and `(` between each and the next,
/// that end after its parent's start (the parent prints the ones before, as its leading comments:
/// a type predicate's annotation, a conditional type with the union as its check type).
/// A union parent starts after a comment only at the child's kept `(`, which prints it outside.
/// Comments outside kept parentheses are included, the generated `fmt` prints them (`outer_leading_comments_len`).
fn leading_comments<'a>(
    node: &AstNode<'_, '_, TSUnionType<'_>>,
    f: &JsFormatter<'_, 'a>,
) -> &'a [Comment] {
    let start = node.span.start;
    let parent_start = node.parent().span().start;
    let before = f.context().comments().all_comments_before(start);
    let mut first = before.len();
    let mut gap_end = start;
    while let Some(comment) = first.checked_sub(1).map(|index| &before[index])
        && comment.span.end > parent_start
        && f.source_text().is_blank_between(comment.span.end, gap_end, "(")
    {
        first -= 1;
        gap_end = comment.span.start;
    }
    &before[first..]
}

/// Position-based variant of the generated `fmt`'s `is_span_suppressed`
/// (`AssignmentLike`'s operator line run is among the leading comments, its mark is not needed).
fn is_suppressed(node: &AstNode<'_, '_, TSUnionType<'_>>, f: &JsFormatter<'_, '_>) -> bool {
    let comments = f.comments();
    leading_comments(node, f)
        .iter()
        .any(|comment| comments.is_suppression_comment(comment) && !comment.preceded_by_newline())
        || comments.has_trailing_suppression_comment(node.span.end)
}

/// Whether `ty` is a union that runs this printer.
/// A suppressed one prints verbatim through the generic path,
/// and its parent lays it out like any other type (`AssignmentLike`, the cast site).
pub fn union_prints_itself(ty: &TSType<'_>, comments: &Comments) -> bool {
    matches!(ty, TSType::TSUnionType(union) if !comments.is_union_suppressed(union.span))
}

/// Whether the comments behind the last member, in the parentheses of the union, belong to the whole union:
/// they do not break it, as they do in `(A | B)[]`.
fn owns_comments_in_parentheses(union: &AstNode<'_, '_, TSUnionType<'_>>) -> bool {
    matches!(
        union.parent(),
        AstNodes::TSTypeOperator(_)
            | AstNodes::TSOptionalType(_)
            | AstNodes::TSRestType(_)
            | AstNodes::TSIndexedAccessType(_)
    )
}

/// Whether a line comment in front of the parenthesis behind the union trails its last member only:
/// `(A | B // c⏎)[]`
pub fn comment_trails_last_member(
    union: &AstNode<'_, '_, TSUnionType<'_>>,
    f: &JsFormatter<'_, '_>,
) -> bool {
    let comments = f.comments();
    comments.has_suppressions()
        && !comments.is_suppressed(union.span.start)
        && union.needs_parentheses(f)
        && !owns_comments_in_parentheses(union)
        && comments.comments_before_closing_paren(union.span.end).is_some_and(|comments| {
            comments.iter().any(|comment| comment.is_line() && !comment.preceded_by_newline())
        })
}

/// Whether an alias-level union owns the break and indentation under the `=`,
/// Prettier's `isUnionType(rightNode) && !shouldHugUnionType(rightNode)`.
/// A suppressed one prints verbatim ([`is_ignored_alias_union`]), a hugged one (`X | null`) inline.
pub fn alias_union_owns_break(ty: &AstNode<'_, '_, TSType<'_>>, f: &JsFormatter<'_, '_>) -> bool {
    matches!(ty.as_kind(), AstNodeKind::TSUnionType(union)
        if union_prints_itself(ty, f.comments()) && !alias_union_hugs(&union, f))
}

fn wraps_one_union(union: &TSUnionType<'_>) -> bool {
    matches!(union.types.as_slice(), [TSType::TSUnionType(_)])
}

/// An ignored union that would not hug breaks behind the `=` as a whole.
pub fn is_ignored_alias_union(ty: &AstNode<'_, '_, TSType<'_>>, f: &JsFormatter<'_, '_>) -> bool {
    matches!(ty.as_kind(), AstNodeKind::TSUnionType(union)
        if !union_prints_itself(ty, f.comments()) && !alias_union_hugs(&union, f))
}

/// The member of `type A = | "VALUE"`, a single-member union that is not parenthesized or nested.
fn single_plain_member<'a, 'b>(union: &'b TSUnionType<'a>) -> Option<&'b TSType<'a>> {
    match union.types.as_slice() {
        [ty] if !matches!(ty, TSType::TSParenthesizedType(_) | TSType::TSUnionType(_)) => Some(ty),
        _ => None,
    }
}

/// Whether an alias-level union prints inline through the hug shortcut (`X | null`),
/// with no break or indentation of its own.
fn alias_union_hugs(union: &AstNode<'_, '_, TSUnionType<'_>>, f: &JsFormatter<'_, '_>) -> bool {
    if wraps_one_union(union) {
        return union.types().iter().any(|member| {
            matches!(member.as_kind(), AstNodeKind::TSUnionType(inner)
                if !union_prints_itself(member.as_ref(), f.comments()) || alias_union_hugs(&inner, f))
        });
    }
    if !should_hug_type(union, f) {
        return false;
    }
    // Several members keep the hug: a line-ending leading comment never changes how they are laid out.
    if union.types.len() != 1 {
        return true;
    }
    // A single member's line-ending leading comments go through the normal union path,
    // so they are printed with correct indentation.
    // ```ts
    // type A =
    //   /** JSDoc */
    //   | 'VALUE';
    // ```
    let has_comment_before_pipe = f.comments().has_leading_own_line_comment(union.span.start);
    // ```ts
    // type A = |
    //   // Comment
    //   'VALUE';
    // ```
    let has_comment_after_pipe = single_plain_member(union)
        .is_some_and(|ty| f.comments().has_leading_own_line_comment(ty.span().start));
    !has_comment_before_pipe && !has_comment_after_pipe
}

/// End of a type alias's left-hand side:
/// after the type parameters when present, after the name otherwise.
pub fn type_alias_left_end(decl: &TSTypeAliasDeclaration) -> u32 {
    decl.type_parameters
        .as_ref()
        .map_or(decl.id.span.end, |type_parameters| type_parameters.span.end)
}

/// Whether an alias-level union relies on the assignment's operator-side break + indent
/// instead of owning them itself (`should_indent_alias_union` is the negation).
/// True when a comment ends the `=` line, or a multi-line `*`-aligned block comment leads the union
/// (`AssignmentLike::right_has_leading_alignable_block_comment` chose the break):
/// - a trailing own-line JSDoc comment, still pending for the union's leading-comments pass
///   the caller decides the comment range to scan, which differs per site
///   ```ts
///   type A = (/** ... */
///   | A
///   | B);
///   ```
/// - an end-of-line comment already consumed by the assignment's left side
///   (hence a printed-comments check, usable after write_left has run);
///   any comment ending the `=` line counts, eol block comments included
///   (`type A = // c` and `type A = /* c */ // c`)
pub fn alias_union_breaks_after_operator(
    decl: &TSTypeAliasDeclaration,
    has_line_ending_trailing_jsdoc_comment: bool,
    comments: &Comments,
) -> bool {
    has_line_ending_trailing_jsdoc_comment
        || comments.printed_comments().last().is_some_and(|comment| {
            comment.span.start > type_alias_left_end(decl)
                && comment.followed_by_newline()
                && !comments.is_line_comment_in_front_of(comment, b'=')
        })
}

fn should_indent_alias_union<'a>(
    alias: &AstNode<'_, 'a, TSTypeAliasDeclaration<'a>>,
    comment_info: LeadingCommentsInfo,
    f: &JsFormatter<'_, 'a>,
) -> bool {
    !alias_union_breaks_after_operator(
        alias,
        comment_info.has_line_ending_trailing_jsdoc_comment
            || comment_info.has_alignable_block_comment,
        f.comments(),
    )
}

/// Where the comments that lead `member` end: a type in a union or an intersection of one member prints alone,
/// so the ones behind that operator (`X | (| // c⏎ A)`) lead it like any other.
fn comments_end_before_member(member: &TSType<'_>, f: &JsFormatter<'_, '_>) -> u32 {
    let start = member.span().start;
    let printed = printed_member(member, f);
    if union_operand(printed).is_some() {
        return start;
    }
    let printed_start = printed.span().start;
    let comments = f.context().comments().comments_before(printed_start);
    if comments.iter().any(|comment| f.comments().is_suppression_comment(comment)) {
        return start;
    }
    printed_start
}

fn has_comment_before_member<'a>(
    member: &AstNode<'_, 'a, TSType<'a>>,
    hoist: CommentHoist,
    f: &JsFormatter<'_, 'a>,
) -> bool {
    let start = comments_end_before_member(member.as_ref(), f);
    let comments = f.context().comments().comments_before(start);
    let keeps_parentheses =
        union_prints_itself(member.as_ref(), f.comments()) && member.needs_parentheses(f);
    if keeps_parentheses {
        outer_leading_comments_len(comments, start, hoist, f) > 0
    } else {
        !comments.is_empty()
    }
}

/// Behind the `|`, a comment at the end of the line trails the member in front of it: `A | // c⏎ B`
fn has_suppression_comment_behind_separator(
    end: u32,
    next_start: u32,
    f: &JsFormatter<'_, '_>,
) -> bool {
    f.comments().has_suppressions()
        && f.comments().all_comments_in_range(end, next_start).any(|comment| {
            f.comments().is_suppression_comment(comment)
                && !comment.preceded_by_newline()
                && comment.followed_by_newline()
        })
}

fn format_union_types<'a>(
    node: &AstNode<'_, 'a, ArenaVec<'a, TSType<'a>>>,
    mut suppressed_node_span: Span,
    should_hug: bool,
    f: &mut JsFormatter<'_, 'a>,
) {
    let mut node_iter = node.iter().peekable();
    while let Some(element) = node_iter.next() {
        let element_span = element.span();
        let hoist = member_comment_hoist(node, element_span);
        let has_leading_comment = !should_hug && has_comment_before_member(&element, hoist, f);
        if suppressed_node_span == element_span
            || (f.comments().has_suppression_comment_behind(element_span)
                && !matches!(element.as_kind(), AstNodeKind::TSUnionType(union)
                    if comment_trails_last_member(&union, f)))
            || node_iter.peek().is_some_and(|next| {
                has_suppression_comment_behind_separator(element_span.end, next.span().start, f)
            })
        {
            write_suppressed_expression(
                element_span,
                suppressed_type_needs_parentheses(&element, f),
                f,
            );
        } else if should_hug {
            write!(f, [element]);
        } else if !f.comments().has_comment_before(element_span.start)
            && let Some(next) = node_iter.peek()
            && f.comments().has_comment_before(next.span().start)
            // Behind the `|`, the comments in front of a type cast trail the member in front of it
            && !f
                .comments()
                .comments_before_iter(next.span().start)
                .any(|comment| f.comments().has_type_cast_tag(comment))
        {
            // The comments behind a member without one in front of it keep the indentation of the `|`
            let comments = f.comments();
            let end = comments
                .end_of_line_comments_after(element_span.end)
                .last()
                .filter(|_| {
                    comments.comments_before_closing_paren(element_span.end).is_some()
                        && element.needs_parentheses(f)
                })
                .map(|comment| comment.span.end);
            if let Some(end) = end {
                let format_element = format_with(|f| {
                    format_content_without_comments_after(&element, end, f);
                });
                write!(f, [align(2, &format_element)]);
            } else {
                write!(f, [align(2, &FormatNodeWithoutTrailingComments(&element))]);
            }
        } else {
            write!(f, [align(2, &element)]);
        }

        if let Some((next_node_span, next_start)) =
            node_iter.peek().map(|next| (next.span(), comments_end_before_member(next.as_ref(), f)))
        {
            let comments_before_separator =
                f.context().comments().comments_before_character(element_span.end, b'|');

            // The next member's suppression comment: own-line before its `|` (hoisted below) or after it.
            // Not this member's same-line trailing run (`| A // prettier-ignore`), which is A's;
            // both views start at the same cursor, so the run is the leading slice of the next member's comments.
            let same_line_trailing_count =
                comments_before_separator.iter().take_while(|c| !c.preceded_by_newline()).count();
            let comments = f.context().comments();
            if comments
                .comments_before_iter(next_node_span.start)
                .skip(same_line_trailing_count)
                .any(|comment| {
                    comments.is_suppression_comment(comment)
                        && (comment.preceded_by_newline() || !comment.followed_by_newline())
                })
            {
                suppressed_node_span = next_node_span;
            }

            // ```ts
            // type Some = A |
            // // comment
            // B
            // ```
            // to
            // ```ts
            // type Some =
            // | A
            // // comment
            // | B
            // ```
            // If there is a leading own line comment between `|` and the next node, we need to put printing comments
            // before `|` instead of after it.
            //
            // NOTE: this is the same hoist rule as `format_hoisted_leading_comments`, but it must stay trailing-style:
            // Prettier preserves a blank line before the comment in union chains (`lines_before`-driven),
            // while collapsing it in binary-like chains (leading-style).
            // One shared rendering would diverge on one of the two.
            //
            // The asymmetry is an attachment artifact on Prettier's side:
            // only its trailing-comment printer preserves the empty line (`printTrailingComment`),
            // and this comment attaches as trailing there, leading in binary-like chains.
            let separator_len = comments_before_separator.len();
            let comments = f.context().comments().comments_before(next_start);
            let (_, behind) = comments.split_at(separator_len);
            let hoisted_len = if behind.iter().any(|comment| goes_before_member_pipe(comment, f)) {
                let keeps_parentheses = node_iter.peek().is_some_and(|next| {
                    union_prints_itself(next.as_ref(), f.comments()) && next.needs_parentheses(f)
                });
                comments_before_member_pipe_len(behind, next_start, keeps_parentheses, f)
            } else {
                0
            };
            let format_comments =
                FormatTrailingComments::TypeOperand(&comments[..separator_len + hoisted_len]);
            if has_leading_comment {
                write!(f, [align(2, &format_comments)]);
            } else {
                write!(f, [format_comments]);
            }

            if should_hug {
                write!(f, [space()]);
            } else {
                write!(f, [soft_line_break_or_space()]);
            }
            write!(f, ["|"]);
        } else if (!should_hug
            || f.comments().unprinted_comments().first().is_some_and(Comment::is_multiline_block))
            && let AstNodes::TSUnionType(parent) = element.parent()
            && parent.needs_parentheses(f)
            && !owns_comments_in_parentheses(parent)
        {
            // ```ts
            // type Foo = (
            // | "thing1" // comment1
            // | "thing2" // comment2
            //            ^^^^^^^^^^^ the following logic is to print comment2,
            // )[]; // comment 3
            //```
            // TODO: We may need to tweak `AstNode<'_, 'a, ArenaVec<'a, T>>` iterator as some of Vec's last elements should have the following span.
            let comments = f.context().comments();
            let comments = if matches!(
                parent.parent(),
                AstNodes::TSUnionType(_) | AstNodes::TSIntersectionType(_)
            ) {
                comments.end_of_line_comments_after(element_span.end)
            } else {
                let comments = comments.comments_before_character(element_span.end, b')');
                let on_line = comments.iter().take_while(|comment| !comment.preceded_by_newline());
                &comments[..on_line.count()]
            };
            write!(f, FormatTrailingComments::Comments(comments));
        }

        if node_iter.peek().is_some() {
            write!(f, space());
        }
    }
}

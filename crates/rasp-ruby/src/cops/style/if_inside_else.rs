use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::if_then_corrector::correct_to_if_then;
use crate::cops::shared::range_with_comments::range_with_comments;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(IfInsideElse),
    ..CopDef::new("Style/IfInsideElse")
};

struct IfInsideElse;

fn end_range(node: Node<'_>) -> Option<Range<'_>> {
    std::iter::once(node)
        .chain(node.ancestors())
        .find_map(Node::loc_end)
}

fn condition_range(node: Node<'_>) -> Option<Range<'_>> {
    let (keyword, condition) = (node.loc_keyword()?, node.condition()?);
    Some(keyword.with_end(condition.end_pos()))
}

fn is_rest_blank(range: Range<'_>) -> bool {
    let line_end = range.src.line_end(range.last_line());
    let rest = range.src.slice(range.end_pos(), line_end).lstrip();
    rest.is_empty() || rest.starts_with('#')
}

fn is_sharing_lines<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    if node.is_then() {
        return false;
    }
    if node.is_modifier_form() {
        return !node.range().begins_its_line();
    }
    let branch = node
        .if_branch()
        .map(|branch| range_with_comments(cx, branch));
    [condition_range(node), end_range(node), branch]
        .into_iter()
        .flatten()
        .any(|range| !range.begins_its_line() || !is_rest_blank(range))
}

fn has_comment_before_if<'a>(cx: &Cx<'a>, node: Node<'a>, nested: Node<'a>) -> bool {
    let (Some(otherwise), Some(keyword)) = (node.loc_else(), nested.loc_keyword()) else {
        return false;
    };
    !nested.is_modifier_form()
        && cx.comments.iter().any(|comment| {
            let position = comment.range.begin_pos();
            position > otherwise.end_pos() && position < keyword.begin_pos()
        })
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, nested: Node<'a>) {
    if nested.is_then() {
        correct_to_if_then(fix, nested, 0);
        return;
    }
    let (Some(otherwise), Some(condition)) = (node.loc_else(), nested.condition()) else {
        return;
    };
    fix.replace(otherwise, format!("elsif {}", condition.source()));
    let branch = nested.if_branch();
    if nested.is_modifier_form() {
        if let Some(branch) = branch {
            fix.remove(branch.range().end().join(condition.range().end()));
        }
        return;
    }
    let (Some(head), Some(end)) = (condition_range(nested), end_range(nested)) else {
        return;
    };
    if let Some(branch) = branch {
        let moved = range_with_comments(cx, branch);
        fix.replace(head, moved.source());
        fix.remove(by_whole_lines(moved, true));
    } else {
        fix.remove(by_whole_lines(head, true));
    }
    fix.remove(condition);
    fix.remove(by_whole_lines(end, true));
}

impl<'a> Cop<'a> for IfInsideElse {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_ternary() || node.is_unless() {
            return;
        }
        let Some(nested) = node.else_branch().filter(|nested| nested.is_if()) else {
            return;
        };
        let Some(keyword) = nested.loc_keyword() else {
            return;
        };
        if (cx.config.truthy("AllowIfModifier") && nested.is_modifier_form())
            || has_comment_before_if(cx, node, nested)
        {
            return;
        }
        let message = "Convert `if` nested inside `else` to `elsif`.";
        cx.add(keyword, message, |fix| {
            if !cx.is_part_of_ignored_node(node) && !is_sharing_lines(cx, nested) {
                correct(cx, fix, node, nested);
                cx.ignore_node(node);
            }
        });
    }
}

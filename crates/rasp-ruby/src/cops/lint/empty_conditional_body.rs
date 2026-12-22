use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::comments_help::is_allowed_by_comments;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(EmptyConditionalBody),
    ..CopDef::new("Lint/EmptyConditionalBody")
};

struct EmptyConditionalBody;

fn is_empty_if_branch(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        !parent.is(Kind::If)
            || parent
                .if_branch()
                .is_none_or(|branch| branch.is(Kind::If) && branch.body().is_none())
    })
}

fn flip_orphaned_else<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let (Some(keyword), Some(condition), Some(branch)) =
        (node.loc_else(), node.condition(), node.else_branch())
    else {
        return;
    };
    fix.replace(
        keyword,
        format!("{} {}", node.inverse_keyword(), condition.source()),
    );
    let to_else =
        is_empty_if_branch(node) && !branch.is(Kind::If) || condition.last_line() == keyword.line();
    let end = if to_else {
        keyword.begin_pos()
    } else {
        (cx.src.line_end(condition.last_line()) + 1).min(cx.src.len())
    };
    fix.remove(cx.range(node.begin_pos(), end));
}

impl<'a> Cop<'a> for EmptyConditionalBody {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_on_one_line = matches!(
            (node.loc_begin(), node.loc_end()),
            (Some(begin), Some(end)) if begin.same_line(end)
        );
        if node.body().is_some() || is_on_one_line || is_allowed_by_comments(cx, node) {
            return;
        }
        let range = node.loc_else().map_or(node.range(), |keyword| {
            node.range().begin().join(keyword.begin())
        });
        let message = format!("Avoid `{}` branches without a body.", node.keyword());
        cx.add(range, message, |fix| {
            let is_flippable = !node.is_elsif()
                && node.else_branch().is_some()
                && node.loc_else().is_some_and(|keyword| keyword.is("else"));
            if is_flippable {
                flip_orphaned_else(cx, fix, node);
            }
        });
    }
}

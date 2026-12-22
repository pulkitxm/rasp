use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::is_blank_line;
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::If,
        Kind::Case,
        Kind::Rescue,
        Kind::WhilePost,
        Kind::UntilPost,
        Kind::While,
        Kind::Until,
    ],
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterMultilineCondition),
    ..CopDef::new("Layout/EmptyLineAfterMultilineCondition")
};

struct EmptyLineAfterMultilineCondition;

fn check<'a>(
    cx: &Cx<'a>,
    offense: Node<'a>,
    condition: Node<'a>,
    is_multiline: bool,
    following: Option<Node<'a>>,
) {
    let line = condition.last_line();
    if is_multiline
        && !is_blank_line(cx, line + 1)
        && following.is_none_or(|node| node.first_line() != line)
    {
        cx.add(
            offense,
            "Use empty line after multiline condition.",
            |fix| {
                fix.insert_after(by_whole_lines(condition, false), "\n");
            },
        );
    }
}

fn check_branch<'a>(cx: &Cx<'a>, branch: Node<'a>, conditions: &[Node<'a>]) {
    if let (Some(first), Some(&last)) = (conditions.first(), conditions.last()) {
        let is_multiline = first.first_line() != last.last_line();
        check(cx, branch, last, is_multiline, branch.body());
    }
}

impl<'a> Cop<'a> for EmptyLineAfterMultilineCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Case => {
                for branch in node.when_branches() {
                    check_branch(cx, branch, &branch.conditions());
                }
            }
            Kind::Rescue => {
                for branch in node.resbody_branches() {
                    let exceptions = branch.exceptions();
                    if exceptions.len() > 1 {
                        check_branch(cx, branch, &exceptions);
                    }
                }
            }
            _ if node.is_ternary() => {}
            _ => {
                let following = if node.is_modifier_form()
                    || node.is_any(&[Kind::WhilePost, Kind::UntilPost])
                {
                    let is_statement = node
                        .parent()
                        .is_some_and(|p| p.is_any(&[Kind::Begin, Kind::Kwbegin]));
                    let Some(next) = node.right_sibling().node().filter(|_| is_statement) else {
                        return;
                    };
                    Some(next)
                } else {
                    node.body()
                };
                if let Some(condition) = node.condition() {
                    check(
                        cx,
                        condition,
                        condition,
                        condition.is_multiline(),
                        following,
                    );
                }
            }
        }
    }
}

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["sort"],
    min_ruby: 30,
    autocorrect: true,
    incompatible: &["Layout/DotPosition"],
    make: |_| Box::new(RedundantDirGlobSort),
    ..CopDef::new("Lint/RedundantDirGlobSort")
};

struct RedundantDirGlobSort;

fn is_single_glob(node: Node<'_>) -> bool {
    let arguments = node.arguments();
    node.is_method_in(&["glob", "[]"])
        && node
            .receiver()
            .is_some_and(|r| r.is(Kind::Const) && r.short_name() == "Dir")
        && arguments.len() < 2
        && !arguments.first().is_some_and(|first| first.is(Kind::Splat))
}

fn has_comparator(node: Node<'_>) -> bool {
    node.parent().is_some_and(Node::is_any_block)
        || node
            .last_argument()
            .is_some_and(|last| last.is(Kind::BlockPass))
}

fn removal_range<'a>(cx: &Cx<'a>, range: Range<'a>) -> Range<'a> {
    let spaced = with_surrounding_space(range, Space::LEFT);
    let follows_comment = cx
        .comment_at_line(spaced.line())
        .is_some_and(|comment| comment.range.end_pos() == spaced.begin_pos());
    let rest = cx
        .src
        .slice(range.end_pos(), cx.src.line_end(range.last_line()));
    if follows_comment && !rest.strip_ws().is_empty() {
        range
    } else {
        spaced
    }
}

impl<'a> Cop<'a> for RedundantDirGlobSort {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.receiver().is_some_and(is_single_glob) || has_comparator(node) {
            return;
        }
        let (Some(dot), Some(selector)) = (node.loc_dot(), node.loc_selector()) else {
            return;
        };
        cx.add(selector, "Remove redundant `sort`.", |fix| {
            let range = dot.join(selector);
            if cx.contains_comment(range) {
                fix.remove(dot);
                fix.remove(selector);
            } else {
                fix.remove(removal_range(cx, range));
            }
        });
    }
}

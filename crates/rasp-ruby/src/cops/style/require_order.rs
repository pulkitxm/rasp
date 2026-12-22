use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::range_with_comments::range_with_comments;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::is_space;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["require", "require_relative"],
    autocorrect: true,
    make: |_| Box::new(RequireOrder),
    ..CopDef::new("Style/RequireOrder")
};

struct RequireOrder;

fn is_block_form(node: Node<'_>) -> bool {
    node.is(Kind::If) && !node.is_modifier_form()
}

fn statement(node: Node<'_>) -> Node<'_> {
    node.parent()
        .filter(|parent| parent.is(Kind::If))
        .unwrap_or(node)
}

fn is_only_require(node: &Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.receiver().is_none()
        && node.child_count() == 3
        && node.is_method_in(&["require", "require_relative"])
}

fn required(sibling: Node<'_>) -> Option<Node<'_>> {
    if !sibling.is(Kind::If) {
        return Some(sibling);
    }
    if is_block_form(sibling) {
        return None;
    }
    [2, 1]
        .iter()
        .filter_map(|&index| sibling.node(index))
        .find(is_only_require)
}

fn name(node: Node<'_>) -> Option<&[u8]> {
    node.first_argument()
        .filter(|first| first.is(Kind::Str))
        .and_then(|first| first.child(0).bytes())
}

fn previous_older_sibling(node: Node<'_>) -> Option<Node<'_>> {
    let mut oldest = None;
    let own = name(node);
    for sibling in statement(node).left_siblings().into_iter().rev() {
        let Some(sibling) = sibling.node() else {
            continue;
        };
        let Some(other) = required(sibling).filter(|other| {
            other.is(Kind::Send)
                && other.is_method(node.method_name())
                && other.has_arguments()
                && other.receiver().is_none()
        }) else {
            break;
        };
        let between = other.range().join(node.range().end());
        let (Some(own), Some(other)) = (own, name(other)) else {
            break;
        };
        if between.source().contains("\n\n") {
            break;
        }
        if own < other {
            oldest = Some(sibling);
        }
    }
    oldest
}

fn has_own_lines(node: Node<'_>) -> bool {
    let range = node.range();
    let line_end = range.src.line_end(range.last_line());
    let rest = range.src.slice(range.end_pos(), line_end);
    let rest = rest.trim_start_matches(is_space);
    range.begins_its_line() && (rest.is_empty() || rest.starts_with('#'))
}

fn move_before<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, moved: Node<'a>, sibling: Node<'a>) {
    let target = by_whole_lines(range_with_comments(cx, sibling), true);
    let mut range = by_whole_lines(range_with_comments(cx, moved), true);
    let mut source = range.source().to_owned();
    if !source.ends_with('\n') {
        source.push('\n');
        range = range.adjust(-1, 0);
    }
    fix.remove(range);
    fix.insert_before(target.begin(), source);
}

impl<'a> Cop<'a> for RequireOrder {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.has_arguments() || node.parent().is_none_or(is_block_form) {
            return;
        }
        let Some(sibling) = previous_older_sibling(node) else {
            return;
        };
        let message = format!("Sort `{}` in alphabetical order.", node.method_name());
        cx.add(node, message, |fix| {
            let moved = statement(node);
            if has_own_lines(sibling) && has_own_lines(moved) {
                move_before(cx, fix, moved, sibling);
            }
        });
    }
}

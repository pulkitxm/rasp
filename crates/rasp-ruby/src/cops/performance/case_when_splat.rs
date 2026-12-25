use super::sources;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::comments_help::find_end_line;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case],
    autocorrect: true,
    make: |_| Box::new(CaseWhenSplat),
    ..CopDef::new("Performance/CaseWhenSplat")
};

struct CaseWhenSplat;

const MSG: &str = "Reordering `when` conditions with a splat to the end of the `when` branches \
                   can improve performance.";
const MSG_ARRAY: &str = "Pass the contents of array literals directly to `when` conditions.";

fn is_array_splat(condition: Node<'_>) -> bool {
    condition.node(0).is_some_and(|value| value.is(Kind::Array))
}

fn is_plain(condition: Node<'_>) -> bool {
    !condition.is(Kind::Splat) || is_array_splat(condition)
}

fn splats<'a>(conditions: &[Node<'a>]) -> Vec<Node<'a>> {
    let last_plain = conditions
        .iter()
        .rposition(|condition| is_plain(*condition));
    let before = &conditions[..last_plain.unwrap_or(0)];
    let splats = before.iter().filter(|condition| !is_plain(**condition));
    splats.copied().collect()
}

fn reordered(conditions: &[Node<'_>]) -> String {
    let (splats, mut others): (Vec<_>, Vec<_>) = conditions
        .iter()
        .partition(|condition| condition.is(Kind::Splat));
    others.extend(splats);
    sources(&others)
}

fn moved_branch(cx: &Cx<'_>, branch: Node<'_>) -> String {
    let indent = spaces(branch.column());
    let conditions = reordered(&branch.conditions());
    let mut text = match branch.body() {
        Some(body) if body.first_line() == branch.first_line() => {
            format!("\n{indent}when {conditions} then {}", body.source())
        }
        Some(body) => format!(
            "\n{indent}when {conditions}\n{}{}",
            spaces(body.column()),
            body.source()
        ),
        None => format!("\n{indent}when {conditions}\n"),
    };
    let last = find_end_line(branch).saturating_sub(1);
    let comments: Vec<_> = cx
        .comments_in_lines(branch.first_line(), last)
        .iter()
        .map(|comment| format!("{}{}", spaces(comment.range.column()), comment.text()))
        .collect();
    text.push_str(&comments.join("\n"));
    text
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, branches: &[Node<'a>], branch: Node<'a>) {
    let index = branches.iter().position(|other| other.same(branch));
    let following = &branches[index.map_or(branches.len(), |index| index + 1)..];
    let conditions = branch.conditions();
    let is_moving = following
        .iter()
        .any(|other| other.conditions().into_iter().any(is_plain));
    if is_moving && let ([next, ..], [.., last]) = (following, branches) {
        fix.remove(cx.range(branch.begin_pos(), next.begin_pos()));
        fix.insert_after(*last, moved_branch(cx, branch));
    } else if let (Some(first), Some(last)) = (conditions.first(), conditions.last()) {
        fix.replace(first.range().join(last.range()), reordered(&conditions));
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let branches = node.when_branches();
    let conditions: Vec<_> = branches
        .iter()
        .flat_map(|branch| branch.conditions())
        .collect();
    for condition in splats(&conditions) {
        let branch = condition.parent()?;
        if cx.is_ignored_node(branch) {
            continue;
        }
        cx.ignore_node(branch);
        let range = branch.loc_keyword()?.join(condition.range());
        let message = if is_array_splat(condition) {
            MSG_ARRAY
        } else {
            MSG
        };
        cx.add(range, message, |fix| correct(cx, fix, &branches, branch));
    }
    Some(())
}

impl<'a> Cop<'a> for CaseWhenSplat {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}

use crate::ast::Node;
use crate::cop::Cx;
use crate::source::Range;
use crate::util::by_whole_lines;

fn canonical_name(cx: &Cx<'_>, name: &str) -> String {
    if cx.config.truthy("ConsiderPunctuation") {
        name.to_lowercase()
    } else {
        name.replace(['-', '_'], "").to_lowercase()
    }
}

fn source_range<'a>(cx: &Cx<'a>, node: Node<'a>) -> Range<'a> {
    if !cx.config.truthy("TreatCommentsAsGroupSeparators")
        && let Some(comment) = cx.comments_of(node).first()
    {
        return comment.range;
    }
    node.range()
}

fn declaration_with_comment<'a>(cx: &Cx<'a>, node: Node<'a>) -> Range<'a> {
    let begin = by_whole_lines(source_range(cx, node), false).begin_pos();
    let end = by_whole_lines(node.range().end(), true).end_pos();
    cx.range(begin, end)
}

pub fn check_order<'a>(
    cx: &Cx<'a>,
    declarations: &[Node<'a>],
    message: impl Fn(&str, &str) -> String,
) {
    let name_of = |node: Node<'a>| node.first_argument().and_then(Node::str_value);
    for pair in declarations.windows(2) {
        let [previous, current] = *pair else {
            continue;
        };
        let (Some(earlier), Some(later)) = (name_of(previous), name_of(current)) else {
            continue;
        };
        if previous.last_line() + 1 != source_range(cx, current).line()
            || canonical_name(cx, later) >= canonical_name(cx, earlier)
            || previous.method_name() != current.method_name()
        {
            continue;
        }
        cx.add(current, message(later, earlier), |fix| {
            let current = declaration_with_comment(cx, current);
            let previous = declaration_with_comment(cx, previous);
            if current.source().ends_with('\n') {
                fix.swap(current, previous);
            } else {
                fix.insert_before(previous, format!("{}\n", current.source()));
                fix.remove(current);
            }
        });
    }
}

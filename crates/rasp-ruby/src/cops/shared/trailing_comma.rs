use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::kind::Kind;
use crate::source::{Range, RubyStr, is_space};

#[derive(Clone, Copy, Debug)]
pub enum Item {
    Parameter,
    Array,
    Hash,
}

impl Item {
    fn describe(self, article: Option<&str>) -> String {
        match self {
            Self::Parameter => format!("parameter of {} method call", article.unwrap_or("a")),
            Self::Array => format!("item of {} array", article.unwrap_or("an")),
            Self::Hash => format!("item of {} hash", article.unwrap_or("a")),
        }
    }
}

pub fn check_literal<'a>(cx: &Cx<'a>, node: Node<'a>, item: Item) {
    let items: Vec<_> = node.child_nodes().collect();
    if let (Some(last), Some(end)) = (items.last(), node.loc_end()) {
        let after = cx.range(last.end_pos(), end.begin_pos());
        check(cx, node, &items, item, after);
    }
}

pub fn check<'a>(cx: &Cx<'a>, node: Node<'a>, items: &[Node<'a>], item: Item, after: Range<'a>) {
    let style = cx
        .config
        .str("EnforcedStyleForMultiline")
        .unwrap_or_default();
    let comma = comma_offset(items, after.source())
        .map(|offset| after.begin_pos() + offset)
        .filter(|&comma| !is_inside_comment(cx, after, comma));
    match comma {
        Some(_) if is_comma_expected(style, node) => {}
        Some(comma) => avoid_comma(cx, cx.range(comma, comma + 1), item, style),
        None if is_comma_expected(style, node) => put_comma(cx, items, item),
        None => {}
    }
}

fn comma_offset(items: &[Node<'_>], after: &str) -> Option<usize> {
    let space: &str = &after[..after.len() - after.trim_start_matches(is_space).len()];
    let is_reachable = !space.contains('\n') || !items.iter().any(|&item| has_heredoc(item));
    (is_reachable && after[space.len()..].starts_with(',')).then_some(space.len())
}

fn is_inside_comment<'a>(cx: &Cx<'a>, after: Range<'a>, comma: usize) -> bool {
    cx.comment_at_line(after.line())
        .is_some_and(|comment| comment.range.begin_pos() < comma)
}

fn has_heredoc(node: Node<'_>) -> bool {
    let value = match node.kind() {
        _ if node.loc(LocKey::HeredocBody).is_some() => return true,
        Kind::Send if node.child_count() == 2 => node.node(0),
        Kind::Send | Kind::Pair | Kind::Hash => node.last_child().node(),
        _ => None,
    };
    value.is_some_and(has_heredoc)
}

fn is_comma_expected(style: &str, node: Node<'_>) -> bool {
    let expected = match style {
        "comma" => has_no_elements_on_same_line,
        "consistent_comma" => is_split_onto_lines,
        "diff_comma" => is_last_item_before_newline,
        _ => return false,
    };
    node.is_multiline() && !is_allowed_multiline_argument(node) && expected(node)
}

fn elements(node: Node<'_>) -> Vec<Node<'_>> {
    if !node.is_call() {
        return node.child_nodes().collect();
    }
    node.arguments()
        .into_iter()
        .flat_map(|argument| {
            if argument.is(Kind::Hash) && argument.is_multiline() && !argument.is_braces() {
                argument.child_nodes().collect()
            } else {
                vec![argument]
            }
        })
        .collect()
}

fn end_location(node: Node<'_>) -> Range<'_> {
    node.loc_end()
        .unwrap_or_else(|| node.range().end().adjust(-1, 0))
}

fn is_allowed_multiline_argument(node: Node<'_>) -> bool {
    elements(node).len() == 1 && !end_location(node).begins_its_line()
}

fn has_no_elements_on_same_line(node: Node<'_>) -> bool {
    let mut ranges: Vec<_> = elements(node).into_iter().map(Node::range).collect();
    ranges.push(end_location(node));
    !ranges
        .windows(2)
        .any(|pair| pair[0].last_line() == pair[1].line())
}

fn is_split_onto_lines(node: Node<'_>) -> bool {
    let Some(last) = node.last_argument().filter(|_| node.is_call()) else {
        return true;
    };
    if node.last_line() != last.last_line() {
        return true;
    }
    if last.is(Kind::Hash) && last.is_braces() {
        return false;
    }
    let line = node
        .loc_selector()
        .map_or_else(|| node.first_line(), Range::line);
    line != last.last_line()
}

fn is_last_item_before_newline(node: Node<'_>) -> bool {
    let Some(last) = node.last_child().node() else {
        return false;
    };
    let after = last.range().end().join(node.range().end()).source();
    let after = after.strip_prefix(',').unwrap_or(after);
    let rest = after.trim_start_matches(is_space);
    after[..after.len() - rest.len()].contains('\n')
        || (rest.starts_with('#') && rest.contains('\n'))
}

fn avoid_comma<'a>(cx: &Cx<'a>, comma: Range<'a>, item: Item, style: &str) {
    let extra = match style {
        "comma" => ", unless each item is on its own line",
        "consistent_comma" => ", unless items are split onto multiple lines",
        "diff_comma" => ", unless that item immediately precedes a newline",
        _ => "",
    };
    let message = format!("Avoid comma after the last {}{extra}.", item.describe(None));
    cx.add(comma, message, |fix| fix.remove(comma));
}

fn put_comma<'a>(cx: &Cx<'a>, items: &[Node<'a>], item: Item) {
    let Some(&last) = items.last() else {
        return;
    };
    if last.is_any(&[Kind::BlockPass, Kind::ForwardedArgs]) {
        return;
    }
    let source = last.source();
    let line = source.rfind('\n').unwrap_or(0);
    let blank = source[line..].len() - source[line..].trim_start_matches(is_space).len();
    let begin = last.begin_pos() + source[..line + blank].char_len();
    let message = format!(
        "Put a comma after the last {}.",
        item.describe(Some("a multiline"))
    );
    cx.add(cx.range(begin, last.end_pos()), message, |fix| {
        fix.insert_after(last, ",");
    });
}

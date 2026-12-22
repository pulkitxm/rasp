use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &[
        "Layout/MultilineMethodCallBraceLayout",
        "Style/RaiseArgs",
        "Style/TrailingCommaInArguments",
    ],
    make: |_| Box::new(HeredocArgumentClosingParenthesis),
    ..CopDef::new("Layout/HeredocArgumentClosingParenthesis")
};

struct HeredocArgumentClosingParenthesis;

crate::regexes! {
    CAN_START_A_LINE = r"\A\s*(?:\z|[,;)\]}#]|&?\.(?!\.))";
    PARENTHESIS_LINE = r"^ *\) {0,20},{0,1} *$";
}

fn has_heredoc(node: Node<'_>) -> bool {
    if node.is(Kind::Send) {
        return node
            .receiver()
            .and_then(|receiver| receiver.loc(LocKey::HeredocEnd))
            .is_some_and(|end| end.end_pos() > node.end_pos());
    }
    node.is_heredoc()
        || (node.is(Kind::Hash)
            && node
                .pairs()
                .into_iter()
                .filter_map(Node::value)
                .any(has_heredoc))
}

fn is_missing_parenthesis(node: Node<'_>, child: Node<'_>, heredoc: Node<'_>) -> bool {
    node.is_call()
        && node.arguments().contains(&child)
        && node.loc_begin().is_some()
        && node
            .loc_end()
            .is_some_and(|end| end.line() != heredoc.last_line())
}

fn outermost_call<'a>(heredoc: Node<'a>) -> Option<Node<'a>> {
    let mut child = heredoc;
    for node in heredoc.ancestors() {
        if is_missing_parenthesis(node, child, heredoc) {
            return Some(node);
        }
        if node.is_heredoc() || (node.is_any_block() && !child.is_block_literal()) {
            return None;
        }
        child = node;
    }
    None
}

fn can_code_after_start_a_line(cx: &Cx<'_>, end: Range<'_>) -> bool {
    let line_end = cx.src.line_end(end.line());
    CAN_START_A_LINE.is_match(cx.src.slice(end.end_pos(), line_end))
}

fn is_followed_by_parenthesis(call: Node<'_>, end: Range<'_>) -> bool {
    call.last_argument()
        .and_then(Node::loc_end)
        .is_some_and(|inner| inner.same_line(end) && end.column() == inner.column() + 1)
}

fn has_argument_after_heredoc(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let Some(end) = node.loc_end() else {
        return true;
    };
    let heredoc_end = node
        .arguments()
        .into_iter()
        .flat_map(Node::each_node)
        .filter_map(|n| Some(n.loc(LocKey::HeredocEnd)?.end_pos()))
        .max();
    heredoc_end.is_some_and(|heredoc| {
        heredoc < end.begin_pos() && !cx.src.slice(heredoc, end.begin_pos()).strip_ws().is_empty()
    })
}

fn internal_comma_size(cx: &Cx<'_>, last: Node<'_>, end: Range<'_>) -> Option<usize> {
    let after = cx.src.slice(last.end_pos(), end.begin_pos());
    let comma = after.find(',')?;
    (comma < after.find('\n')?).then(|| after[..=comma].char_len())
}

fn external_comma_size(cx: &Cx<'_>, position: usize) -> Option<usize> {
    let after = cx.src.from(position);
    let spaces = after.bytes().take(20).take_while(|&b| b == b' ').count();
    after[spaces..].starts_with(',').then_some(spaces + 1)
}

fn removed_parenthesis<'a>(cx: &Cx<'a>, call: Node<'a>, end: Range<'a>) -> Option<Range<'a>> {
    let position = call.end_pos();
    let begin = if PARENTHESIS_LINE.is_match(cx.line(end.line())) {
        position - call.source().rsplit_once('\n')?.1.char_len() - 1
    } else {
        position - 1
    };
    let comma = usize::from(cx.src.char(position) == Some(','));
    Some(cx.range(begin, position + comma))
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, call: Node<'a>, end: Range<'a>) {
    let (Some(last), Some(removed)) = (call.last_argument(), removed_parenthesis(cx, call, end))
    else {
        cx.abort();
        return;
    };
    fix.remove(removed);
    fix.insert_after(last, ")");
    if let Some(size) = internal_comma_size(cx, last, end) {
        fix.remove(last.range().end().resize(size));
    }
    if let Some(size) = external_comma_size(cx, call.end_pos()) {
        fix.remove(call.range().end().resize(size));
        fix.insert_after(last, ",");
    }
}

impl<'a> Cop<'a> for HeredocArgumentClosingParenthesis {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let heredoc = node.arguments().into_iter().find(|&arg| has_heredoc(arg));
        let Some(call) = heredoc.and_then(outermost_call) else {
            return;
        };
        let Some(end) = call.loc_end() else {
            return;
        };
        if node.ancestors().any(Node::is_keywords)
            || !can_code_after_start_a_line(cx, end)
            || is_followed_by_parenthesis(call, end)
            || has_argument_after_heredoc(cx, node)
            || has_argument_after_heredoc(cx, call)
        {
            return;
        }
        let message = "Put the closing parenthesis for a method call with a HEREDOC parameter \
                       on the same line as the HEREDOC opening.";
        cx.add(end, message, |fix| correct(cx, fix, call, end));
    }
}

use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    incompatible: &[
        "Lint/AmbiguousBlockAssociation",
        "Style/MethodCallWithArgsParentheses",
        "Style/NestedParenthesizedCalls",
        "Style/TrailingCommaInArguments",
        "Style/TrailingCommaInArrayLiteral",
        "Style/TrailingCommaInHashLiteral",
    ],
    make: |_| Box::new(BlockEndNewline),
    ..CopDef::new("Layout/BlockEndNewline")
};

struct BlockEndNewline;

fn heredoc_argument(node: Option<Node<'_>>) -> Option<Node<'_>> {
    let node = node.filter(|n| n.is_call())?;
    let is_heredoc = |arg: &Node<'_>| arg.is(Kind::Str) && arg.is_heredoc();
    let found = node.arguments().into_iter().rfind(is_heredoc);
    found.or_else(|| heredoc_argument(node.node(0)))
}

fn heredoc_after_block_end(node: Node<'_>) -> Option<Range<'_>> {
    let heredoc = heredoc_argument(node.body())?.loc(LocKey::HeredocEnd)?;
    (heredoc.begin_pos() > node.loc_end()?.begin_pos()).then_some(heredoc)
}

fn has_inner_heredoc_correction(node: Node<'_>, end: Range<'_>) -> bool {
    node.descendants().any(|block| {
        block.is_any_block()
            && block.is_multiline()
            && block
                .loc_end()
                .is_some_and(|inner| inner.same_line(end) && !inner.begins_its_line())
            && heredoc_after_block_end(block).is_some()
    })
}

fn code_range<'a>(cx: &Cx<'a>, range: Range<'a>) -> Range<'a> {
    let line = range.last_line();
    match cx.comment_at_line(line) {
        Some(comment) => {
            let code = range.with_end(comment.range.begin_pos());
            code.resize(code.source().rstrip().char_len())
        }
        None => range.with_end(cx.src.line_end(line)),
    }
}

impl<'a> Cop<'a> for BlockEndNewline {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let last = node.child_nodes().last().and_then(Node::expr);
        let (Some(end), Some(last)) = (node.loc_end(), last) else {
            return;
        };
        let range = last.end().join(end);
        let text = range.source().lstrip();
        if node.is_single_line() || end.begins_its_line() || text.starts_with(';') {
            return;
        }
        let (line, column) = (end.line(), end.column() + 1);
        let message = format!("Expression at {line}, {column} should be on its own line.");
        cx.add(end, message, |fix| {
            if has_inner_heredoc_correction(node, end) {
                return;
            }
            if let Some(heredoc) = heredoc_after_block_end(node) {
                let code = code_range(cx, range);
                fix.remove(code);
                fix.insert_after(heredoc, format!("\n{}", code.source().strip_ws()));
            } else {
                fix.replace(range, format!("\n{text}"));
            }
        });
    }
}

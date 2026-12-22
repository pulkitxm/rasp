use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::comments_help::find_end_line;
use crate::cops::shared::dig_help::is_dig;
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["dig"],
    autocorrect: true,
    make: |_| Box::new(DigChain),
    ..CopDef::new("Style/DigChain")
};

struct DigChain;

fn loses_heredoc<'a>(cx: &Cx<'a>, range: Range<'a>, arguments: &[Node<'a>]) -> bool {
    range.line() != range.last_line()
        && cx
            .tokens_within(range)
            .iter()
            .filter(|token| token.is("tSTRING_END"))
            .any(|token| {
                !arguments
                    .iter()
                    .any(|arg| arg.range().contains(token.range(cx.src)))
            })
}

impl<'a> Cop<'a> for DigChain {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if cx.is_ignored_node(node) || node.loc_dot().is_none() || !is_dig(node) {
            return;
        }
        let mut arguments = node.arguments();
        let mut begin = None;
        let mut current = node;
        while let Some(receiver) = current.receiver().filter(|r| is_dig(*r)) {
            arguments.splice(0..0, receiver.arguments());
            cx.ignore_node(receiver);
            begin = receiver.loc_selector();
            current = receiver;
        }
        let Some(range) = begin.map(|begin| begin.with_end(node.end_pos())) else {
            return;
        };
        let forwarded = arguments.iter().position(|arg| arg.is(Kind::ForwardedArgs));
        if forwarded.is_some_and(|index| index + 1 < arguments.len()) {
            return;
        }
        let sources: Vec<_> = arguments.iter().map(|arg| arg.source()).collect();
        let replacement = format!("dig({})", sources.join(", "));
        cx.add(
            range,
            format!("Use `{replacement}` instead of chaining."),
            |fix| {
                if loses_heredoc(cx, range, &arguments) {
                    return;
                }
                fix.replace(range, &replacement);
                let last = find_end_line(node).saturating_sub(1);
                for comment in cx.comments_in_lines(node.first_line(), last).iter().rev() {
                    if comment.range.begin_pos() < range.end_pos() {
                        fix.insert_before(node, format!("{}\n", comment.text()));
                    }
                }
            },
        );
    }
}

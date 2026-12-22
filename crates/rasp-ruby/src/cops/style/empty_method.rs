use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(EmptyMethod),
    ..CopDef::new("Style/EmptyMethod")
};

struct EmptyMethod;

const MSG_COMPACT: &str = "Put empty method definitions on a single line.";
const MSG_EXPANDED: &str = "Put the `end` of empty method definitions on the next line.";

fn is_compact(node: Node<'_>) -> bool {
    node.is_single_line()
        || node.receiver().is_some_and(Node::is_multiline)
        || node.arguments().iter().any(|arg| arg.is_multiline())
}

fn is_compact_disallowed(cx: &Cx<'_>) -> bool {
    cx.all
        .for_enabled_cop("Style/SingleLineMethods")
        .bool("AllowIfMethodIsEmpty")
        == Some(false)
}

fn has_heredoc_before_end<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let range = node.range();
    let lines = range.with_begin(range.begin_pos() - range.column());
    cx.tokens_within(lines).iter().any(|token| {
        matches!(token.kind, "tSTRING_BEG" | "tXSTRING_BEG")
            && token.range(cx.src).source().starts_with("<<")
    })
}

fn receiver_scope(node: Node<'_>) -> String {
    let (Some(receiver), Some(keyword)) = (node.receiver(), node.loc_keyword()) else {
        return String::new();
    };
    let source = receiver.source();
    let between = keyword.end().with_end(receiver.begin_pos());
    if between.source().contains('(') {
        format!("({source}).")
    } else {
        format!("{source}.")
    }
}

fn corrected(node: Node<'_>, joint: &str) -> String {
    let sources: Vec<_> = node.arguments().iter().map(|arg| arg.source()).collect();
    let arguments = if sources.is_empty() {
        String::new()
    } else if node.args_node().is_some_and(Node::is_parenthesized) {
        format!("({})", sources.join(", "))
    } else {
        format!(" {}", sources.join(", "))
    };
    let scope = receiver_scope(node);
    format!("def {scope}{}{arguments}{joint}end", node.method_name())
}

impl<'a> Cop<'a> for EmptyMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.body().is_some() || cx.contains_comment(node) {
            return;
        }
        let is_compact_style = cx.is_style("compact");
        let is_correct = if is_compact_style {
            is_compact(node) || is_compact_disallowed(cx)
        } else {
            node.is_multiline()
        };
        if is_correct {
            return;
        }
        let (message, joint) = if is_compact_style {
            (MSG_COMPACT, "; ".to_owned())
        } else {
            (MSG_EXPANDED, format!("\n{}", spaces(node.column())))
        };
        cx.add(node, message, |fix| {
            let correction = corrected(node, &joint);
            let is_too_long = is_compact_style
                && cx
                    .max_line_length()
                    .is_some_and(|max| correction.char_len() > max);
            if !is_too_long && !has_heredoc_before_end(cx, node) {
                fix.replace(node, correction);
            }
        });
    }
}

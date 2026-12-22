use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::heredoc::reindent;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr, Kind::Xstr],
    autocorrect: true,
    make: |_| Box::new(ClosingHeredocIndentation),
    ..CopDef::new("Layout/ClosingHeredocIndentation")
};

struct ClosingHeredocIndentation;

fn leading_spaces(range: Range<'_>) -> usize {
    range
        .source_line()
        .bytes()
        .take_while(|&b| b == b' ')
        .count()
}

fn outermost_call(node: Node<'_>) -> Node<'_> {
    let mut node = node;
    while let Some(parent) = node.parent().filter(|parent| parent.is(Kind::Send)) {
        node = parent;
    }
    node
}

impl<'a> Cop<'a> for ClosingHeredocIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(end) = node.loc(LocKey::HeredocEnd) else {
            return;
        };
        if !node.source().starts_with("<<-") && !node.source().starts_with("<<~") {
            return;
        }
        let opening = leading_spaces(node.range());
        let closing = leading_spaces(end);
        let is_argument = node.is_argument();
        let used_in = node
            .parent()
            .filter(|_| is_argument || node.is_chained())
            .map(|parent| leading_spaces(outermost_call(parent).range()));
        if opening == closing || used_in == Some(closing) {
            return;
        }
        let text = end.source_line();
        let message = format!(
            "`{}` is not aligned with `{}`{}.",
            text.strip_ws(),
            node.range().source_line().strip_ws(),
            if is_argument {
                " or beginning of method definition"
            } else {
                ""
            }
        );
        cx.add(end, message, |fix| {
            fix.replace(end, reindent(text, closing, opening));
        });
    }
}

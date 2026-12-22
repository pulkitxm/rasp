use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr],
    autocorrect: true,
    make: |_| Box::new(EmptyHeredoc),
    ..CopDef::new("Style/EmptyHeredoc")
};

struct EmptyHeredoc;

impl<'a> Cop<'a> for EmptyHeredoc {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(body), Some(end)) = (node.loc(LocKey::HeredocBody), node.loc(LocKey::HeredocEnd))
        else {
            return;
        };
        if !body.is_empty() {
            return;
        }
        cx.add(
            node,
            "Use an empty string literal instead of heredoc.",
            |fix| {
                let quotes = cx.all.for_enabled_cop("Style/StringLiterals");
                let is_double = quotes.str("EnforcedStyle") == Some("double_quotes");
                fix.replace(node, if is_double { "\"\"" } else { "''" });
                fix.remove(by_whole_lines(body, true));
                fix.remove(by_whole_lines(end, true));
            },
        );
    }
}

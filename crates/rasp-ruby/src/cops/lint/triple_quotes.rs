use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr],
    autocorrect: true,
    incompatible: &["Lint/ImplicitStringConcatenation"],
    make: |_| Box::new(TripleQuotes),
    ..CopDef::new("Lint/TripleQuotes")
};

struct TripleQuotes;

const MSG: &str =
    "Delimiting a string with multiple quotes has no effect, use a single quote instead.";

impl<'a> Cop<'a> for TripleQuotes {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let empty: Vec<_> = node
            .child_nodes()
            .filter(|n| n.is(Kind::Str) && n.child(0).bytes().is_some_and(<[u8]>::is_empty))
            .collect();
        let quotes = node
            .source()
            .chars()
            .take_while(|c| matches!(c, '\'' | '"'))
            .count();
        if empty.is_empty() || quotes < 3 {
            return;
        }
        let kept = usize::from(empty.len() == node.child_nodes().count());
        cx.add(node, MSG, |fix| {
            for part in &empty[kept..] {
                fix.remove(*part);
            }
        });
    }
}

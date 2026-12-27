use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class, Kind::Module],
    autocorrect: true,
    make: |_| Box::new(SingleLineRbiClassModuleDefinitions),
    ..CopDef::new("Sorbet/SingleLineRbiClassModuleDefinitions")
};

const MESSAGE: &str = "Empty class/module definitions in RBI files should be on a single line.";

struct SingleLineRbiClassModuleDefinitions;

fn header_end(node: Node<'_>) -> Option<usize> {
    let superclass = node.node(1).filter(|_| node.is(Kind::Class));
    superclass.or_else(|| node.node(0)).map(Node::end_pos)
}

impl<'a> Cop<'a> for SingleLineRbiClassModuleDefinitions {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.body().is_some() || node.is_single_line() {
            return;
        }
        cx.add(node, MESSAGE, |fix| {
            let gap = header_end(node)
                .zip(node.loc_end())
                .map(|(begin, end)| cx.range(begin, end.begin_pos()));
            if let Some(gap) = gap.filter(|gap| gap.source().trim().is_empty())
                && let Some(line_break) = gap.source().chars().position(|char| char == '\n')
            {
                let begin = gap.begin_pos() + line_break;
                fix.replace(cx.range(begin, gap.end_pos()), "; ");
            }
        });
    }
}

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::place::{has_own_lines, is_statement};
use crate::kind::Kind;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyHook),
    ..CopDef::new("RSpec/EmptyHook")
};

struct EmptyHook;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if !Language::of(cx).is_hook(node) || node.body().is_some() {
        return None;
    }
    cx.add(node.send_node()?, "Empty hook detected.", |fix| {
        let is_around = node.is_method("around");
        if (!is_around || !cx.keeps_code())
            && is_statement(node)
            && (has_own_lines(node) || !node.range().begins_its_line())
        {
            fix.remove(with_surrounding_space(node, Space::LEFT));
        }
    });
    Some(())
}

impl<'a> Cop<'a> for EmptyHook {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}

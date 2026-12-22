use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::for_statement_removal;
use std::collections::HashSet;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["require", "require_relative"],
    autocorrect: true,
    make: |_| Box::new(DuplicateRequire::default()),
    ..CopDef::new("Lint/DuplicateRequire")
};

#[derive(Default)]
struct DuplicateRequire<'a> {
    required: HashSet<(u32, &'a str, Node<'a>)>,
}

impl<'a> Cop<'a> for DuplicateRequire<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let (Some(parent), &[argument]) = (node.parent(), arguments.as_slice()) else {
            return;
        };
        if !node.receiver().is_none_or(|r| r.is_global_const("Kernel"))
            || !parent.is_any(&[Kind::Begin, Kind::Kwbegin])
        {
            return;
        }
        let method = node.method_name();
        if !self.required.insert((parent.id(), method, argument)) {
            cx.add(node, format!("Duplicate `{method}` detected."), |fix| {
                fix.remove(for_statement_removal(node));
            });
        }
    }
}

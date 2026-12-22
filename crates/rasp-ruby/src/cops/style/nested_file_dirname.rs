use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["dirname"],
    min_ruby: 31,
    autocorrect: true,
    make: |_| Box::new(NestedFileDirname),
    ..CopDef::new("Style/NestedFileDirname")
};

struct NestedFileDirname;

fn is_file_dirname(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.is_method("dirname")
        && node
            .receiver()
            .is_some_and(|receiver| receiver.is_global_const("File"))
}

fn path_with_level(node: Node<'_>, level: usize) -> Option<(&str, usize)> {
    let argument = node.first_argument()?;
    if is_file_dirname(argument) {
        path_with_level(argument, level + 1)
    } else {
        Some((argument.source(), level))
    }
}

impl<'a> Cop<'a> for NestedFileDirname {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.parent().is_some_and(is_file_dirname)
            || !node.first_argument().is_some_and(is_file_dirname)
        {
            return;
        }
        let (Some((path, level)), Some(selector)) = (path_with_level(node, 1), node.loc_selector())
        else {
            return;
        };
        let replacement = format!("dirname({path}, {level})");
        let range = selector.with_end(node.end_pos());
        cx.add(range, format!("Use `{replacement}` instead."), |fix| {
            fix.replace(range, replacement);
        });
    }
}

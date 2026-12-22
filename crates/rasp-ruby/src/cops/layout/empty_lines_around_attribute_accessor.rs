use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::{
    insert_blank_line_after, is_enable_directive, is_followed_by_blank_line,
};
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["attr_reader", "attr_writer", "attr_accessor", "attr"],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAroundAttributeAccessor),
    ..CopDef::new("Layout/EmptyLinesAroundAttributeAccessor")
};

struct EmptyLinesAroundAttributeAccessor;

fn is_accessor(node: Node<'_>) -> bool {
    node.receiver().is_none() && node.has_arguments() && COP.methods.contains(&node.method_name())
}

fn is_allowed_after(cx: &Cx<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Alias => cx.config.truthy("AllowAliasSyntax"),
        Kind::Send => {
            is_accessor(node)
                || ["AllowedMethods", "IgnoredMethods", "ExcludedMethods"]
                    .iter()
                    .flat_map(|key| cx.config.strings(key))
                    .any(|name| node.is_method(&name))
        }
        _ => false,
    }
}

impl<'a> Cop<'a> for EmptyLinesAroundAttributeAccessor {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_accessor(node)
            || is_followed_by_blank_line(cx, node.last_line(), is_enable_directive)
            || node.parent().is_none_or(|parent| parent.is(Kind::If))
        {
            return;
        }
        let Some(next) = node.right_sibling().node().filter(|n| n.expr().is_some()) else {
            return;
        };
        if node.last_line() == next.first_line() || is_allowed_after(cx, next) {
            return;
        }
        cx.add(node, "Add an empty line after attribute accessor.", |fix| {
            let lines = by_whole_lines(node, false);
            insert_blank_line_after(cx, fix, lines, is_enable_directive);
        });
    }
}

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["[]", "fetch"],
    autocorrect: true,
    make: |_| Box::new(EnvHome),
    ..CopDef::new("Style/EnvHome")
};

struct EnvHome;

impl<'a> Cop<'a> for EnvHome {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let is_env_home = node.receiver().is_some_and(|r| r.is_global_const("ENV"))
            && arguments
                .first()
                .is_some_and(|name| name.is(Kind::Str) && name.str_value() == Some("HOME"));
        let has_default = matches!(arguments.as_slice(), [_, default] if !default.is(Kind::Nil));
        if is_env_home && !has_default && !node.is_block_literal() {
            cx.add(node, "Use `Dir.home` instead.", |fix| {
                fix.replace(node, "Dir.home");
            });
        }
    }
}

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["include", "extend", "prepend"],
    make: |_| Box::new(MixinUsage),
    ..CopDef::new("Style/MixinUsage")
};

struct MixinUsage;

impl<'a> Cop<'a> for MixinUsage {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let is_at_top_level = || {
            node.ancestors()
                .all(|ancestor| ancestor.is_any(&[Kind::Kwbegin, Kind::Begin, Kind::If, Kind::Def]))
        };
        if node.receiver().is_none()
            && !arguments.is_empty()
            && arguments.iter().all(|argument| argument.is(Kind::Const))
            && is_at_top_level()
        {
            let message = format!(
                "`{}` is used at the top level. Use inside `class` or `module`.",
                node.method_name()
            );
            cx.offense(node, message);
        }
    }
}

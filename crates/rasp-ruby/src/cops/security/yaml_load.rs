use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["load"],
    max_ruby: 30,
    autocorrect: true,
    make: |_| Box::new(YamlLoad),
    ..CopDef::new("Security/YAMLLoad")
};

struct YamlLoad;

impl<'a> Cop<'a> for YamlLoad {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.receiver().is_some_and(|r| r.is_global_const("YAML"))
            && let Some(selector) = node.loc_selector()
        {
            cx.add(
                selector,
                "Prefer using `YAML.safe_load` over `YAML.load`.",
                |fix| fix.replace(selector, "safe_load"),
            );
        }
    }
}

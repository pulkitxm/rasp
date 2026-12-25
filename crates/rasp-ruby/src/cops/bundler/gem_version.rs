use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::gem_declaration::{check_version, is_gem_declaration};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["gem"],
    make: |cx| Box::new(GemVersion(cx.config.strings("AllowedGems"))),
    ..CopDef::new("Bundler/GemVersion")
};

struct GemVersion(Vec<String>);

impl<'a> Cop<'a> for GemVersion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let name = node.first_argument().and_then(Node::str_value);
        let is_allowed = || self.0.iter().any(|allowed| Some(allowed.as_str()) == name);
        if is_gem_declaration(node) && !is_allowed() {
            check_version(cx, node, "Gem");
        }
    }
}

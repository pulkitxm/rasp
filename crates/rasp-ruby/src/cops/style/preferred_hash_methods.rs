use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["has_key?", "has_value?", "key?", "value?"],
    autocorrect: true,
    make: |_| Box::new(PreferredHashMethods),
    ..CopDef::new("Style/PreferredHashMethods")
};

struct PreferredHashMethods;

impl<'a> Cop<'a> for PreferredHashMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_verbose = cx.is_style("verbose");
        let name = node.method_name();
        let Some(selector) = node
            .loc_selector()
            .filter(|_| name.starts_with("has_") != is_verbose && node.arguments().len() == 1)
        else {
            return;
        };
        let preferred = if is_verbose {
            format!("has_{name}")
        } else {
            name.replacen("has_", "", 1)
        };
        cx.add(
            selector,
            format!("Use `Hash#{preferred}` instead of `Hash#{name}`."),
            |fix| fix.replace(selector, &preferred),
        );
    }
}

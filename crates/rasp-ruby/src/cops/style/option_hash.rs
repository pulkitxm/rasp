use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Args],
    make: |cx| {
        Box::new(OptionHash {
            allowed_methods: cx.config.strings("Allowlist"),
            suspicious_names: cx.config.strings("SuspiciousParamNames"),
        })
    },
    ..CopDef::new("Style/OptionHash")
};

struct OptionHash {
    allowed_methods: Vec<String>,
    suspicious_names: Vec<String>,
}

impl<'a> Cop<'a> for OptionHash {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(options) = node.last_child().node().filter(|options| {
            options.is(Kind::Optarg)
                && options
                    .sym(0)
                    .is_some_and(|name| self.suspicious_names.iter().any(|other| other == name))
                && options
                    .node(1)
                    .is_some_and(|value| value.is(Kind::Hash) && value.child_count() == 0)
        }) else {
            return;
        };
        let is_accepted = node.parent().is_none_or(|method| {
            method
                .each_node()
                .any(|n| n.is_any(&[Kind::Zsuper, Kind::Super]))
                || self
                    .allowed_methods
                    .iter()
                    .any(|name| name == method.method_name())
        });
        if !is_accepted {
            cx.offense(options, "Prefer keyword arguments to options hashes.");
        }
    }
}

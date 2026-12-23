use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Alias, Kind::Def, Kind::Defs, Kind::Send],
    methods: &["alias_method"],
    make: |_| Box::new(ImplicitConversionMethod),
    ..CopDef::new("Sorbet/ImplicitConversionMethod")
};

const METHODS: &[&str] = &["to_ary", "to_int", "to_hash", "to_str"];

struct ImplicitConversionMethod;

fn conversion(node: Node<'_>) -> Option<Node<'_>> {
    let name = match node.kind() {
        Kind::Alias => node.node(0)?,
        Kind::Send => node.first_argument()?,
        _ => {
            let is_conversion = node.is_method_in(METHODS) && !node.has_arguments();
            return is_conversion.then_some(node);
        }
    };
    let is_conversion = name.is(Kind::Sym) && METHODS.contains(&name.sym(0)?);
    is_conversion.then_some(name)
}

impl<'a> Cop<'a> for ImplicitConversionMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(found) = conversion(node) {
            let message = "Avoid implicit conversion methods, as Sorbet does not support them. \
                           Explicity convert to the desired type instead.";
            cx.offense(found, message);
        }
    }
}

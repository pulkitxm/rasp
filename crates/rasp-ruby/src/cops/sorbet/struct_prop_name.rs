use super::structure::is_structure;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::configurable_naming::{ForbiddenNames, is_valid_name};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["const", "prop"],
    make: |cx| {
        Box::new(StructPropName {
            allowed: AllowedPatterns::new(cx),
            forbidden: ForbiddenNames::new(cx),
        })
    },
    ..CopDef::new("Sorbet/StructPropName")
};

struct StructPropName {
    allowed: AllowedPatterns,
    forbidden: ForbiddenNames,
}

const SCOPES: &[Kind] = &[
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
    Kind::Def,
    Kind::Defs,
];

fn is_in_structure(node: Node<'_>) -> bool {
    node.ancestor_of(SCOPES)
        .filter(|scope| scope.is(Kind::Class))
        .and_then(|class| class.node(1))
        .is_some_and(is_structure)
}

impl<'a> Cop<'a> for StructPropName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node
            .receiver()
            .is_some_and(|receiver| !receiver.is(Kind::Self_))
        {
            return;
        }
        let symbol = node.first_argument().filter(|name| name.is(Kind::Sym));
        let Some((symbol, name)) = symbol.and_then(|symbol| Some((symbol, symbol.sym(0)?))) else {
            return;
        };
        if !is_in_structure(node) || self.allowed.matches(cx, name) {
            return;
        }
        if self.forbidden.contains(cx, name) {
            let message = format!("`{name}` is forbidden, use another property name instead.");
            cx.offense(symbol, message);
        } else if !is_valid_name(cx, node, name) {
            let message = format!("Use {} for T::Struct property names.", cx.style());
            cx.offense(symbol, message);
        }
    }
}

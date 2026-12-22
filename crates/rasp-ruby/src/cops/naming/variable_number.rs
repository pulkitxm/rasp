use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::configurable_naming::{is_class_emitter_method, is_listed};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Sym,
        Kind::Defs,
        Kind::Arg,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Def,
    ],
    make: |cx| {
        Box::new(VariableNumber {
            allowed_names: cx.config.strings("AllowedIdentifiers"),
            allowed: AllowedPatterns::new(cx),
        })
    },
    ..CopDef::new("Naming/VariableNumber")
};

crate::regexes! {
    SNAKE_CASE = r"(?:\D|_\d+|\A\d+)\z";
    NORMAL_CASE = r"(?:\D|[^_\d]\d+|\A\d+)\z|\A_\d+\z";
    NON_INTEGER = r"(\D|\A\d+)\z|\A_\d+\z";
}

struct VariableNumber {
    allowed_names: Vec<String>,
    allowed: AllowedPatterns,
}

impl VariableNumber {
    fn is_valid(&self, cx: &Cx<'_>, node: Node<'_>, name: &str) -> bool {
        let format = match cx.style() {
            "snake_case" => &SNAKE_CASE,
            "non_integer" => &NON_INTEGER,
            _ => &NORMAL_CASE,
        };
        format.is_match(name)
            || is_class_emitter_method(node, name)
            || self.allowed.matches(cx, name)
    }
}

impl<'a> Cop<'a> for VariableNumber {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (name, range, label, setting) = match node.kind() {
            Kind::Sym => (node.sym(0), node.expr(), "symbol", "CheckSymbols"),
            Kind::Def | Kind::Defs => (
                Some(node.method_name()),
                node.loc_name(),
                "method name",
                "CheckMethodNames",
            ),
            _ => (node.sym(0), node.loc_name(), "variable", ""),
        };
        let (Some(name), Some(range)) = (name.filter(|name| !name.is_empty()), range) else {
            return;
        };
        if is_listed(&self.allowed_names, name)
            || !(setting.is_empty() || cx.config.truthy(setting))
            || self.is_valid(cx, node, name)
        {
            return;
        }
        cx.offense(range, format!("Use {} for {label} numbers.", cx.style()));
    }
}

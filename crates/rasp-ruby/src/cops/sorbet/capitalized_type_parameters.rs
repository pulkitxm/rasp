use super::signature::{builders, is_signature};
use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Send, Kind::Csend],
    methods: &["type_parameter"],
    autocorrect: true,
    make: |_| Box::new(CapitalizedTypeParameters),
    ..CopDef::new("Sorbet/CapitalizedTypeParameters")
};

crate::patterns! {
    TYPE_PARAMETER = r"(send (const {nil? cbase} :T) :type_parameter ...)";
}

crate::regexes! {
    CAPITALIZED = r"^[A-Z]";
}

struct CapitalizedTypeParameters;

fn capitalized(name: &str) -> String {
    let mut characters = name.chars();
    let first = characters.next().map(char::to_uppercase);
    let rest = characters.as_str().to_lowercase();
    first.into_iter().flatten().chain(rest.chars()).collect()
}

fn surrounding_signature(node: Node<'_>) -> Option<Node<'_>> {
    node.ancestors().find(|ancestor| is_signature(*ancestor))
}

fn is_taken(scope: Node<'_>, symbol: &str, name: &str) -> bool {
    let mut others = scope
        .descendants_of(&[Kind::Sym])
        .filter_map(|other| other.sym(0));
    others.any(|other| other != symbol && capitalized(other) == name)
}

fn check_names<'a>(cx: &Cx<'a>, call: Node<'a>) {
    for argument in call.arguments() {
        let symbol = argument.sym(0).filter(|_| argument.is(Kind::Sym));
        let Some(symbol) = symbol.filter(|symbol| !CAPITALIZED.is_match(symbol)) else {
            continue;
        };
        cx.add(argument, "Type parameters must be capitalized.", |fix| {
            let name = capitalized(symbol);
            let scope = surrounding_signature(argument).unwrap_or(call);
            if !is_taken(scope, symbol, &name) {
                fix.replace(argument, Value::Sym(name).inspect());
            }
        });
    }
}

impl<'a> Cop<'a> for CapitalizedTypeParameters {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_signature(node) {
            for call in builders(node) {
                if call.is_command("type_parameters") {
                    check_names(cx, call);
                }
            }
        } else if TYPE_PARAMETER.matches(node) {
            check_names(cx, node);
        }
    }
}

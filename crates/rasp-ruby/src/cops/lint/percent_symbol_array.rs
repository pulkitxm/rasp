use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    make: |_| Box::new(PercentSymbolArray),
    ..CopDef::new("Lint/PercentSymbolArray")
};

struct PercentSymbolArray;

const MSG: &str = "Within `%i`/`%I`, ':' and ',' are unnecessary and may be unwanted in the \
                   resulting symbols.";

crate::regexes! {
    ALPHANUMERIC = "[[:alnum:]]";
}

fn has_colon_or_comma(symbol: Node<'_>) -> bool {
    symbol.sym(0).is_some_and(|name| {
        ALPHANUMERIC.is_match(name) && (name.starts_with(':') || name.ends_with(','))
    })
}

impl<'a> Cop<'a> for PercentSymbolArray {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_percent_literal_of("iI") || !node.child_nodes().any(has_colon_or_comma) {
            return;
        }
        cx.add(node, MSG, |fix| {
            for symbol in node.child_nodes() {
                if symbol.source().ends_with(',') {
                    fix.remove_trailing(symbol, 1);
                }
                if symbol.source().starts_with(':') {
                    fix.remove_leading(symbol, 1);
                }
            }
        });
    }
}

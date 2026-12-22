use std::collections::HashMap;

use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Block,
    ],
    autocorrect: true,
    make: |cx| {
        Box::new(CollectionMethods {
            preferred: preferred_methods(cx),
            accepting_symbol: cx.config.strings("MethodsAcceptingSymbol"),
        })
    },
    ..CopDef::new("Style/CollectionMethods")
};

const DEFAULTS: &[&str] = &[
    "map", "map!", "flat_map", "reduce", "find", "select", "include?",
];

struct CollectionMethods {
    preferred: HashMap<String, String>,
    accepting_symbol: Vec<String>,
}

fn preferred_methods(cx: &Cx<'_>) -> HashMap<String, String> {
    let pairs: Vec<_> = cx
        .config
        .map("PreferredMethods")
        .into_iter()
        .flat_map(|map| map.iter())
        .filter(|(_, value)| value.truthy())
        .map(|(key, value): (_, &Value)| (key.clone(), value.to_string()))
        .collect();
    let is_override = |name: &String| {
        !DEFAULTS.contains(&name.as_str()) && pairs.iter().any(|(_, preferred)| preferred == name)
    };
    pairs
        .iter()
        .filter(|(name, _)| !is_override(name))
        .cloned()
        .collect()
}

impl CollectionMethods {
    fn has_implicit_block(&self, node: Node<'_>) -> bool {
        node.last_argument().is_some_and(|argument| {
            argument.is(Kind::BlockPass)
                || (argument.is(Kind::Sym)
                    && self
                        .accepting_symbol
                        .iter()
                        .any(|name| node.is_method(name)))
        })
    }
}

impl<'a> Cop<'a> for CollectionMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let call = if node.is_any_block() {
            node.send_node()
        } else {
            Some(node).filter(|node| self.has_implicit_block(*node))
        };
        let Some((call, selector)) = call.and_then(|call| Some((call, call.loc_selector()?)))
        else {
            return;
        };
        let current = call.method_name();
        if let Some(preferred) = self.preferred.get(current) {
            let message = format!("Prefer `{preferred}` over `{current}`.");
            cx.add(selector, message, |fix| fix.replace(selector, preferred));
        }
    }
}

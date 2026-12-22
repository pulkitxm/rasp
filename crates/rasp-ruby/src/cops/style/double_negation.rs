use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["!"],
    autocorrect: true,
    make: |_| Box::new(DoubleNegation),
    ..CopDef::new("Style/DoubleNegation")
};

struct DoubleNegation;

const MSG: &str = "Avoid the use of double negation (`!!`).";

fn is_negation(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.is_method("!")
}

fn is_part_of_longer_negation(node: Node<'_>, inner: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|p| is_negation(p) && p.receiver().is_some_and(|r| r.same(node)))
        || inner.receiver().is_some_and(is_negation)
}

fn is_define_method(node: Node<'_>) -> bool {
    node.send_node().is_some_and(|send| {
        send.is(Kind::Send) && send.is_method_in(&["define_method", "define_singleton_method"])
    })
}

fn definition(node: Node<'_>) -> Option<Node<'_>> {
    node.ancestors().find_map(|ancestor| {
        if ancestor.is_any_def() {
            Some(ancestor)
        } else if is_define_method(ancestor) {
            ancestor.send_node()
        } else {
            None
        }
    })
}

fn last_child(node: Node<'_>) -> Option<Option<Node<'_>>> {
    match node.kind() {
        Kind::Rescue => last_child(node.body()?),
        Kind::Ensure => last_child(node.child_nodes().next()?),
        _ => Some(node.child_nodes().next_back()),
    }
}

fn is_end_of_method_definition(node: Node<'_>) -> Option<bool> {
    let Some(definition) = definition(node) else {
        return Some(false);
    };
    let last = last_child(if definition.is(Kind::Send) {
        definition
    } else {
        definition.body()?
    })?;
    if let Some(conditional) = node.ancestors().find(|n| n.kind().is_conditional()) {
        let parent = node
            .ancestors()
            .find(|n| !n.is_any(&[Kind::Pair, Kind::Hash, Kind::Array]))?;
        return Some(if parent.is(Kind::Begin) {
            node.first_line() == parent.last_line()
        } else {
            last?.last_line() <= conditional.last_line()
        });
    }
    let last = last?;
    let is_collection = last.is_any(&[Kind::Pair, Kind::Hash])
        || last.parent().is_some_and(|parent| parent.is(Kind::Array));
    Some(!is_collection && last.first_line() <= node.first_line())
}

fn is_allowed_in_returns(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| parent.is(Kind::Return))
        || is_end_of_method_definition(node).unwrap_or(true)
}

impl<'a> Cop<'a> for DoubleNegation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(inner), Some(selector)) = (node.receiver(), node.loc_selector()) else {
            return;
        };
        if !is_negation(inner)
            || inner.child_count() != 2
            || node.child_count() != 2
            || !node.is_prefix_bang()
            || is_part_of_longer_negation(node, inner)
            || (cx.is_style("allowed_in_returns") && is_allowed_in_returns(node))
        {
            return;
        }
        cx.add(selector, MSG, |fix| {
            fix.remove(selector);
            fix.insert_after(node, ".nil?");
        });
    }
}

use std::collections::HashMap;

use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;

const ITERATING_METHODS: &[&str] = &[
    "all?",
    "any?",
    "bsearch",
    "bsearch_index",
    "chain",
    "chunk",
    "chunk_while",
    "collect",
    "collect!",
    "collect_concat",
    "combination",
    "count",
    "cycle",
    "d_permutation",
    "delete_if",
    "detect",
    "drop",
    "drop_while",
    "each",
    "each_cons",
    "each_entry",
    "each_index",
    "each_key",
    "each_pair",
    "each_slice",
    "each_value",
    "each_with_index",
    "each_with_object",
    "entries",
    "fetch",
    "fetch_values",
    "filter",
    "filter_map",
    "find",
    "find_all",
    "find_index",
    "flat_map",
    "grep",
    "grep_v",
    "group_by",
    "has_key?",
    "inject",
    "keep_if",
    "lazy",
    "map",
    "map!",
    "max",
    "max_by",
    "merge",
    "merge!",
    "min",
    "min_by",
    "minmax",
    "minmax_by",
    "none?",
    "one?",
    "partition",
    "permutation",
    "product",
    "reduce",
    "reject",
    "reject!",
    "repeat",
    "repeated_combination",
    "reverse_each",
    "select",
    "select!",
    "slice_after",
    "slice_before",
    "slice_when",
    "sort",
    "sort!",
    "sort_by",
    "sum",
    "take",
    "take_while",
    "tally",
    "to_h",
    "transform_keys",
    "transform_keys!",
    "transform_values",
    "transform_values!",
    "uniq",
    "with_index",
    "with_object",
    "zip",
];

#[must_use]
pub fn is_counted(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        Kind::If
            | Kind::While
            | Kind::Until
            | Kind::For
            | Kind::Csend
            | Kind::Block
            | Kind::BlockPass
            | Kind::Rescue
            | Kind::When
            | Kind::InPattern
            | Kind::And
            | Kind::Or
            | Kind::OrAsgn
            | Kind::AndAsgn
    )
}

#[must_use]
pub fn is_non_iterating_block(node: Node<'_>) -> bool {
    let call = match node.kind() {
        Kind::Block => Some(node),
        Kind::BlockPass => node.parent(),
        _ => None,
    };
    call.is_some_and(|call| !call.is_method_in(ITERATING_METHODS))
}

#[derive(Debug, Default)]
pub struct RepeatedCsend<'a>(HashMap<&'a str, Node<'a>>);

impl<'a> RepeatedCsend<'a> {
    pub fn is_repeated(&mut self, node: Node<'a>) -> bool {
        node.receiver()
            .filter(|receiver| receiver.is(Kind::Lvar))
            .and_then(|receiver| receiver.sym(0))
            .is_some_and(|name| !self.0.entry(name).or_insert(node).same(node))
    }

    pub fn reset_on_lvasgn(&mut self, node: Node<'a>) {
        if let Some(name) = node.sym(0) {
            self.0.remove(name);
        }
    }
}

#[must_use]
pub fn counted_complexity<'a>(
    body: Node<'a>,
    mut score: impl FnMut(Node<'a>, &mut RepeatedCsend<'a>) -> u32,
) -> u32 {
    let mut repeated = RepeatedCsend::default();
    let mut total = 1;
    for node in body.each_node() {
        if node.is(Kind::Lvasgn) {
            repeated.reset_on_lvasgn(node);
        } else {
            total += score(node, &mut repeated);
        }
    }
    total
}

#[must_use]
pub fn cyclomatic_score<'a>(node: Node<'a>, repeated: &mut RepeatedCsend<'a>) -> u32 {
    let is_discounted =
        is_non_iterating_block(node) || (node.is(Kind::Csend) && repeated.is_repeated(node));
    u32::from(!is_discounted)
}

fn defined_method<'a>(node: Node<'a>) -> Option<&'a str> {
    if node.is_any_def() {
        return Some(node.method_name());
    }
    let send = node.send_node().filter(|send| {
        send.is(Kind::Send) && send.is_command("define_method") && send.child_count() == 3
    })?;
    let name = send.node(2)?;
    match name.kind() {
        Kind::Sym => name.sym(0),
        Kind::Str => name.str_value(),
        _ => None,
    }
}

#[must_use]
pub fn method_to_check<'a>(
    node: Node<'a>,
    cx: &Cx<'a>,
    patterns: &AllowedPatterns,
) -> Option<(&'a str, Node<'a>, f64)> {
    let name = defined_method(node)?;
    if is_allowed_method(cx.config, name) || patterns.matches(cx, name) {
        return None;
    }
    let body = node.body()?;
    let Some(max) = cx.config.float("Max") else {
        cx.abort();
        return None;
    };
    Some((name, body, max))
}

pub fn check_counted<'a>(
    node: Node<'a>,
    cx: &Cx<'a>,
    patterns: &AllowedPatterns,
    label: &str,
    score: impl FnMut(Node<'a>, &mut RepeatedCsend<'a>) -> u32,
) {
    if let Some((name, body, max)) = method_to_check(node, cx, patterns) {
        let complexity = counted_complexity(body, score);
        if f64::from(complexity) > max {
            cx.offense(
                node,
                format!(
                    "{label} complexity for `{name}` is too high. [{complexity}/{}]",
                    max.floor()
                ),
            );
        }
    }
}

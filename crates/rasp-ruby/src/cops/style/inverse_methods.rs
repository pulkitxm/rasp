use rustc_hash::FxHashMap;

use crate::ast::{Child, Node};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Block,
    ],
    methods: &["!"],
    autocorrect: true,
    incompatible: &["Style/Not", "Style/SymbolProc"],
    make: |cx| {
        Box::new(InverseMethods {
            methods: inverses(cx, "InverseMethods"),
            blocks: inverses(cx, "InverseBlocks"),
        })
    },
    ..CopDef::new("Style/InverseMethods")
};

const CLASS_COMPARISONS: &[&str] = &["<=", ">=", "<", ">"];
const EQUALITY_METHODS: &[&str] = &["==", "!=", "=~", "!~", "<=", ">=", "<", ">"];

crate::regexes! {
    CAMEL_CASE = r"[A-Z]+[a-z]+";
}

struct InverseMethods {
    methods: FxHashMap<String, String>,
    blocks: FxHashMap<String, String>,
}

fn inverses(cx: &Cx<'_>, key: &str) -> FxHashMap<String, String> {
    let pairs: Vec<_> = cx
        .config
        .map(key)
        .into_iter()
        .flatten()
        .filter_map(|(name, inverse)| match inverse {
            Value::Sym(inverse) => Some((name.strip_prefix(':')?.to_owned(), inverse.clone())),
            _ => None,
        })
        .collect();
    let inverted = pairs
        .clone()
        .into_iter()
        .map(|(name, inverse)| (inverse, name));
    pairs.iter().cloned().chain(inverted).collect()
}

struct Candidate<'a> {
    call: Node<'a>,
    left: Node<'a>,
    right: Option<Node<'a>>,
}

fn candidate(node: Node<'_>) -> Option<Candidate<'_>> {
    let receiver = node
        .receiver()
        .filter(|_| node.is(Kind::Send) && node.child_count() == 2)?;
    let (call, arguments) = match receiver.kind() {
        Kind::Send | Kind::Csend => (receiver, receiver.arguments()),
        Kind::Begin if receiver.child_count() == 1 => {
            let call = receiver.node(0).filter(|call| call.is_call())?;
            (call, call.arguments())
        }
        kind if kind.is_any_block() => {
            let call = receiver
                .send_node()
                .filter(|call| call.is_call() && call.child_count() == 2)?;
            (call, Vec::new())
        }
        _ => return None,
    };
    Some(Candidate {
        call,
        left: call.receiver()?,
        right: arguments.first().copied().filter(|_| arguments.len() == 1),
    })
}

fn is_camel_case_constant(node: Node<'_>) -> bool {
    node.is(Kind::Const) && CAMEL_CASE.is_match(node.source())
}

fn is_negated(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| parent.is_method("!"))
}

fn is_keeping_parentheses(node: Node<'_>, call: Node<'_>) -> bool {
    let is_enclosed = node
        .receiver()
        .is_some_and(|receiver| receiver.is(Kind::Begin))
        || node.is_parenthesized();
    is_enclosed
        && call.is_operator_method()
        && node.parent().is_some_and(|parent| {
            let is_binary_operator = parent.is_operator_method()
                && parent.loc_dot().is_none()
                && !parent.is_method_in(&["[]", "[]="]);
            let is_receiver = || {
                parent
                    .receiver()
                    .is_some_and(|receiver| receiver.same(node))
            };
            parent.is_call() && (is_binary_operator || is_receiver())
        })
}

fn remove_negation<'a>(fix: &mut Corrector<'a>, node: Node<'a>, call: Node<'a>) {
    let (Some(selector), Some(receiver)) = (node.loc_selector(), node.receiver()) else {
        return;
    };
    if is_keeping_parentheses(node, call) {
        let range = if node.is_parenthesized() {
            selector
        } else {
            selector.with_end(receiver.begin_pos())
        };
        fix.remove(range);
        return;
    }
    fix.remove(selector.with_end(call.begin_pos()));
    if call.is_method_in(EQUALITY_METHODS)
        || call.parent().is_some_and(|parent| parent.is(Kind::Begin))
    {
        fix.remove(call.range().end().join(node.range().end()));
    }
}

fn negated_result(body: Node<'_>) -> Option<Node<'_>> {
    let result = if body.is(Kind::Begin) {
        body.last_child().node()?
    } else {
        body
    };
    let is_negation = result.is_call() && result.last_child() == Child::Sym("!");
    let is_inequality = || {
        result.is(Kind::Send) && result.receiver().is_some() && result.is_method_in(&["!=", "!~"])
    };
    (is_negation || is_inequality()).then_some(result)
}

fn correct_result<'a>(fix: &mut Corrector<'a>, result: Node<'a>) {
    let Some(selector) = result.loc_selector() else {
        return;
    };
    match selector.source() {
        "!=" => fix.replace(selector, "=="),
        "!~" => fix.replace(selector, "=~"),
        _ => {
            if let Some(dot) = result.loc_dot() {
                fix.remove(dot.with_end(result.end_pos()));
            }
            fix.remove(selector);
        }
    }
}

fn message(method: &str, inverse: &str) -> String {
    format!("Use `{inverse}` instead of inverting `{method}`.")
}

impl InverseMethods {
    fn check_send<'a>(&self, cx: &Cx<'a>, node: Node<'a>) {
        let Some(found) = candidate(node) else {
            return;
        };
        let call = found.call;
        let Some(inverse) = self.methods.get(call.method_name()) else {
            return;
        };
        let is_class_comparison = call.is_method_in(CLASS_COMPARISONS);
        if is_negated(node)
            || (call.is(Kind::Csend)
                && (is_class_comparison || call.is_method_in(&["any?", "none?"])))
            || cx.is_part_of_ignored_node(node)
            || (is_class_comparison
                && (is_camel_case_constant(found.left)
                    || found.right.is_some_and(is_camel_case_constant)))
        {
            return;
        }
        cx.add(node, message(call.method_name(), inverse), |fix| {
            remove_negation(fix, node, call);
            if let Some(selector) = call.loc_selector() {
                fix.replace(selector, inverse);
            }
        });
    }

    fn check_block<'a>(&self, cx: &Cx<'a>, node: Node<'a>) {
        let Some(call) = node
            .send_node()
            .filter(|call| call.is_call() && call.child_count() == 2 && call.receiver().is_some())
        else {
            return;
        };
        let Some(result) = node.body().and_then(negated_result) else {
            return;
        };
        let Some(inverse) = self.blocks.get(call.method_name()) else {
            return;
        };
        if (is_negated(node) && node.parent().is_some_and(is_negated))
            || node.each_node().any(|child| child.is(Kind::Next))
        {
            return;
        }
        cx.ignore_node(result);
        cx.add(node, message(call.method_name(), inverse), |fix| {
            if let Some(selector) = call.loc_selector() {
                fix.replace(selector, inverse);
            }
            correct_result(fix, result);
        });
    }
}

impl<'a> Cop<'a> for InverseMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_any_block() {
            self.check_block(cx, node);
        } else {
            self.check_send(cx, node);
        }
    }
}

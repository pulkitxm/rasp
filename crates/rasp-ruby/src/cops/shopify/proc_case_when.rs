use rustc_hash::FxHashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

crate::patterns! {
    PROC = r"{({block numblock} (send nil? {:lambda :proc}) ...) ({block numblock} (send (const {nil? cbase} :Proc) :new) ...)}";
}

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case],
    make: |_| Box::new(ProcCaseWhen::default()),
    ..CopDef::new("Style/ProcCaseWhen")
};

const MSG: &str = "Avoid a `case`/`when` where every `when` is a proc or value literal: \
each proc literal allocates a new `Proc` every time the `case` is evaluated and adds \
`Proc#call` overhead, and the whole thing is just a harder-to-read `if`/`elsif` tree. \
Use `if`/`elsif` instead.";

#[derive(Clone, Copy, PartialEq)]
enum Condition {
    Proc,
    Value,
    Other,
}

type Constants<'a> = FxHashMap<&'a str, Condition>;

#[derive(Default)]
struct ProcCaseWhen<'a> {
    constants: Option<Constants<'a>>,
}

fn condition(node: Node<'_>, constants: &Constants<'_>) -> Condition {
    let frozen = node
        .receiver()
        .filter(|_| node.is(Kind::Send) && node.is_method("freeze"));
    let node = frozen.unwrap_or(node);
    if PROC.matches(node) {
        Condition::Proc
    } else if node.is_basic_literal() {
        Condition::Value
    } else if node.is(Kind::Const) {
        let known = constants.get(node.short_name());
        known.copied().unwrap_or(Condition::Other)
    } else {
        Condition::Other
    }
}

fn constants<'a>(cx: &Cx<'a>) -> Constants<'a> {
    let mut found = Constants::default();
    let nodes = cx.file.root.into_iter().flat_map(Node::each_node);
    for constant in nodes.filter(|node| node.is(Kind::Casgn)) {
        if let Some(value) = constant.node(2) {
            found.insert(
                constant.short_name(),
                condition(value, &Constants::default()),
            );
        }
    }
    found
}

impl<'a> Cop<'a> for ProcCaseWhen<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.condition().is_none() {
            return;
        }
        let constants = self.constants.get_or_insert_with(|| constants(cx));
        let mut has_proc = false;
        for when in node.when_branches() {
            for found in when.conditions() {
                match condition(found, constants) {
                    Condition::Proc => has_proc = true,
                    Condition::Value => {}
                    Condition::Other => return,
                }
            }
        }
        if has_proc {
            cx.offense(node, MSG);
        }
    }
}

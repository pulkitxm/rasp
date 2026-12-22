use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::flow::{is_every_branch, is_terminating_call};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Until,
        Kind::For,
        Kind::WhilePost,
        Kind::UntilPost,
        Kind::While,
        Kind::Block,
    ],
    make: |cx| {
        Box::new(UnreachableLoop {
            allowed: AllowedPatterns::new(cx),
        })
    },
    ..CopDef::new("Lint/UnreachableLoop")
};

const ENUMERABLE_METHODS: &[&str] = &[
    "all?",
    "any?",
    "chain",
    "chunk",
    "chunk_while",
    "collect",
    "collect_concat",
    "compact",
    "count",
    "cycle",
    "detect",
    "drop",
    "drop_while",
    "each",
    "each_cons",
    "each_entry",
    "each_slice",
    "each_with_index",
    "each_with_object",
    "entries",
    "filter",
    "filter_map",
    "find",
    "find_all",
    "find_index",
    "first",
    "flat_map",
    "grep",
    "grep_v",
    "group_by",
    "include?",
    "inject",
    "lazy",
    "map",
    "max",
    "max_by",
    "member?",
    "min",
    "min_by",
    "minmax",
    "minmax_by",
    "none?",
    "one?",
    "partition",
    "reduce",
    "reject",
    "reverse_each",
    "select",
    "slice_after",
    "slice_before",
    "slice_when",
    "sort",
    "sort_by",
    "sum",
    "take",
    "take_while",
    "tally",
    "to_a",
    "to_h",
    "to_set",
    "uniq",
    "zip",
];
const CONTINUE_KEYWORDS: &[Kind] = &[Kind::Next, Kind::Redo];

struct UnreachableLoop {
    allowed: AllowedPatterns,
}

impl UnreachableLoop {
    fn is_loop_method<'a>(&self, cx: &Cx<'a>, node: Node<'a>) -> bool {
        node.send_node().is_some_and(|send| {
            (send.is_method_in(ENUMERABLE_METHODS)
                || send.is_enumerator_method()
                || send.is_method("loop"))
                && !self.allowed.matches(cx, send.source())
        })
    }

    fn is_after_continue<'a>(&self, cx: &Cx<'a>, statement: Node<'a>) -> bool {
        let siblings = statement.left_siblings();
        siblings.into_iter().filter_map(Child::node).any(|sibling| {
            !sibling.kind().is_loop()
                && !self.is_loop_method(cx, sibling)
                && sibling.descendants_of(CONTINUE_KEYWORDS).next().is_some()
        })
    }

    fn is_break<'a>(&self, cx: &Cx<'a>, node: Node<'a>) -> bool {
        match node.kind() {
            Kind::Return | Kind::Break => true,
            Kind::Begin | Kind::Kwbegin => node
                .child_nodes()
                .find(|statement| self.is_break(cx, *statement))
                .is_some_and(|statement| !self.is_after_continue(cx, statement)),
            _ => {
                is_terminating_call(node)
                    || is_every_branch(node, |branch| self.is_break(cx, branch))
            }
        }
    }
}

fn statements(body: Node<'_>) -> Vec<Node<'_>> {
    if body.is(Kind::Begin) {
        body.child_nodes().collect()
    } else {
        vec![body]
    }
}

fn may_continue(statement: Node<'_>) -> bool {
    statement
        .descendants_of(&[Kind::Or])
        .last()
        .and_then(Node::rhs)
        .is_some_and(|rhs| rhs.is_any(CONTINUE_KEYWORDS))
}

impl<'a> Cop<'a> for UnreachableLoop {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_any_block() && !self.is_loop_method(cx, node) {
            return;
        }
        let is_single = node
            .body()
            .map(statements)
            .unwrap_or_default()
            .into_iter()
            .find(|&statement| self.is_break(cx, statement))
            .is_some_and(|statement| {
                !self.is_after_continue(cx, statement) && !may_continue(statement)
            });
        if is_single {
            cx.offense(node, "This loop will have at most one iteration.");
        }
    }
}

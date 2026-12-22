use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_receivers::is_allowed_receiver;
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &[
        "reject", "reject!", "select", "select!", "filter", "filter!", "grep_v",
    ],
    min_ruby: 24,
    autocorrect: true,
    make: |_| Box::new(CollectionCompact),
    ..CopDef::new("Style/CollectionCompact")
};

struct CollectionCompact;

fn is_nil_block_pass(node: Node<'_>) -> bool {
    node.is(Kind::BlockPass)
        && node
            .node(0)
            .is_some_and(|arg| arg.is(Kind::Sym) && arg.sym(0) == Some("nil?"))
}

fn is_nil_pattern(node: Node<'_>) -> bool {
    node.is(Kind::Nil) || node.is_global_const("NilClass")
}

fn receiver_of<'a>(node: Node<'a>, method: &str) -> Option<Node<'a>> {
    (node.is_call() && node.child_count() == 2 && node.is_method(method))
        .then(|| node.receiver())
        .flatten()
}

fn is_nil_block(node: Node<'_>, block: Node<'_>) -> Option<bool> {
    let body = block.body()?;
    let check = if node.is_method_in(&["reject", "reject!"]) {
        body
    } else {
        receiver_of(body, "!")?
    };
    let checked = receiver_of(check, "nil?").filter(|n| n.is(Kind::Lvar))?;
    Some(match block.kind() {
        Kind::Numblock => checked.sym(0) == Some("_1"),
        Kind::Itblock => checked.sym(0) == Some("it"),
        _ => block.arguments().last()?.source() == checked.source(),
    })
}

fn offense_range(node: Node<'_>) -> Option<Range<'_>> {
    let argument = node.first_argument();
    let is_whole = node.child_count() == 3
        && argument.is_some_and(|argument| match node.method_name() {
            "reject" | "reject!" => is_nil_block_pass(argument),
            "grep_v" => is_nil_pattern(argument),
            _ => false,
        });
    let end = if is_whole {
        node
    } else {
        let block = node
            .block_node()
            .filter(|_| node.child_count() == 2 && !node.is_method("grep_v"))?;
        is_nil_block(node, block)?.then_some(block)?
    };
    Some(node.loc_selector()?.with_end(end.end_pos()))
}

impl<'a> Cop<'a> for CollectionCompact {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if cx.ruby < 26 && node.is_method_in(&["filter", "filter!"]) {
            return;
        }
        let Some((receiver, range)) = node.receiver().zip(offense_range(node)) else {
            return;
        };
        let is_enumerator = receiver.is_call() && receiver.is_method_in(&["to_enum", "lazy"]);
        if is_allowed_receiver(cx, receiver) || (cx.ruby <= 30 && is_enumerator) {
            return;
        }
        let good = if node.is_bang_method() {
            "compact!"
        } else {
            "compact"
        };
        let message = format!("Use `{good}` instead of `{}`.", range.source());
        cx.add(range, message, |fix| fix.replace(range, good));
    }
}

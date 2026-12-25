use super::sources;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::pattern::Capture;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::Block],
    methods: &["inject", "reduce", "sum"],
    min_ruby: 24,
    autocorrect: true,
    make: |_| Box::new(Sum),
    ..CopDef::new("Performance/Sum")
};

crate::patterns! {
    OPERATION = r"{(sym :+) (block_pass (sym :+))}";
    MAP = r"{(block $(call _ {:map :collect}) ...) $(call _ {:map :collect} (block_pass _))}";
    WITH_BLOCK = r"(block $(call _ {:inject :reduce} _?) (args (arg $_) (arg $_)) $(send (lvar $_) :+ (lvar $_)))";
}

struct Sum;

fn better(start: Option<Node<'_>>, block: Option<Node<'_>>) -> String {
    let is_zero = |start: &Node<'_>| start.is(Kind::Int) && start.child(0).int() == Some(0);
    let start = start.filter(|start| !is_zero(start));
    let arguments: Vec<_> = start.into_iter().chain(block).collect();
    if arguments.is_empty() {
        "sum".to_owned()
    } else {
        format!("sum({})", sources(&arguments))
    }
}

fn check_operation<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let arguments = node.arguments();
    let (start, operation) = match arguments[..] {
        [operation] => (None, operation),
        [start, operation] => (Some(start), operation),
        _ => return None,
    };
    if !node.is_method_in(&["inject", "reduce"])
        || !OPERATION.matches(operation)
        || (start.is_none() && cx.config.truthy("OnlySumOrWithInitialValue"))
    {
        return None;
    }
    let better = better(start, None);
    let first = start.map_or_default(|start| format!("{}, ", start.source()));
    let ampersand = if operation.is(Kind::BlockPass) {
        "&"
    } else {
        ""
    };
    let current = format!("{}({first}{ampersand}:+)", node.method_name());
    let is_array = |receiver: Node<'_>| receiver.is(Kind::Array);
    let unless = if start.is_none() && !node.receiver().is_some_and(is_array) {
        format!(", unless calling `{current}` on an empty array")
    } else {
        String::new()
    };
    let range = node.loc_selector()?.with_end(node.end_pos());
    let message = format!("Use `{better}` instead of `{current}`{unless}.");
    cx.add(range, message, |fix| {
        if start.is_some() || !is_safe(cx) {
            fix.replace(range, &better);
        }
    });
    Some(())
}

fn is_safe(cx: &Cx<'_>) -> bool {
    cx.config.bool("SafeAutoCorrect") != Some(false)
}

fn after_receiver(node: Node<'_>) -> Range<'_> {
    let receiver = node.receiver().map(Node::end_pos);
    receiver.map_or(node.range(), |end| node.range().with_begin(end))
}

fn check_map<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let arguments = node.arguments();
    if !node.is_method("sum") || arguments.len() > 1 || node.is_block_literal() {
        return None;
    }
    let start = arguments.first().copied();
    if start.is_some_and(|start| start.is(Kind::BlockPass)) {
        return None;
    }
    let map = MAP
        .captures(node.receiver()?)?
        .iter()
        .find_map(Capture::node)?;
    let dot = map.loc_dot().map(Range::source);
    let sum = better(start, None);
    let message = format!(
        "Use `{sum} {{ ... }}` instead of `{} {{ ... }}{}{sum}`.",
        map.method_name(),
        dot.unwrap_or(".")
    );
    let block = map.last_argument().filter(|last| last.is(Kind::BlockPass));
    cx.add(
        map.loc_selector()?.with_end(node.end_pos()),
        message,
        |fix| {
            fix.remove(after_receiver(node));
            let dot = dot.unwrap_or_default();
            fix.replace(
                after_receiver(map),
                format!("{dot}{}", better(start, block)),
            );
        },
    );
    Some(())
}

fn check_block<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = WITH_BLOCK.captures(node)?;
    let (send, body) = (found[0].node()?, found[3].node()?);
    let (total, item) = (found[1].sym(), found[2].sym());
    let operands = (found[4].sym(), found[5].sym());
    if operands != (total, item) && operands != (item, total) {
        return None;
    }
    let start = send.first_argument();
    let better = better(start, None);
    let first = start.map_or_default(|start| format!("({})", start.source()));
    let message = format!(
        "Use `{better}` instead of `{}{first} {{ |{total}, {item}| {} }}`.",
        send.method_name(),
        body.source()
    );
    let range = send.loc_selector()?.join(node.loc_end()?);
    cx.add(range, message, |fix| {
        if start.is_some() || !is_safe(cx) {
            fix.replace(range, &better);
        }
    });
    Some(())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if node.is(Kind::Block) {
        return check_block(node, cx);
    }
    let is_empty_array =
        |receiver: Node<'_>| receiver.is(Kind::Array) && receiver.child_count() == 0;
    if !node.receiver().is_some_and(is_empty_array) {
        check_operation(node, cx);
        check_map(node, cx);
    }
    Some(())
}

impl<'a> Cop<'a> for Sum {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}

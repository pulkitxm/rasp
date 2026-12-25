use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_receivers::is_allowed_receiver;
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::BlockPass, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(HashEachMethods),
    ..CopDef::new("Style/HashEachMethods")
};

const ARRAY_CONVERTERS: &[&str] = &[
    "assoc", "chunk", "flatten", "rassoc", "sort", "sort_by", "to_a",
];

struct HashEachMethods;

struct KeysOrValues<'a> {
    call: Node<'a>,
    receiver: Option<Node<'a>>,
    selector: Range<'a>,
    prefer: String,
}

fn keys_or_values(each: Node<'_>) -> Option<KeysOrValues<'_>> {
    let call = each
        .receiver()
        .filter(|call| each.is_call() && each.is_method("each") && call.is_call())?;
    let is_match = call.child_count() == 2 && call.is_method_in(&["keys", "values"]);
    is_match.then_some(KeysOrValues {
        call: each,
        receiver: call.receiver(),
        selector: call.loc_selector()?,
        prefer: format!("each_{}", call.method_name().trim_end_matches('s')),
    })
}

fn root_receiver(node: Node<'_>) -> Option<Node<'_>> {
    let receiver = node.receiver()?;
    root_receiver(receiver).or(Some(receiver))
}

fn is_handleable(block: Node<'_>) -> bool {
    let is_array_converter =
        block
            .send_node()
            .and_then(|send| send.node(0))
            .is_some_and(|preceding| {
                (preceding.is_call() || preceding.is_any_block())
                    && preceding.is_method_in(ARRAY_CONVERTERS)
            });
    let Some(root) = root_receiver(block).filter(|_| !is_array_converter) else {
        return false;
    };
    let is_mutated = block
        .each_node()
        .any(|node| node.is(Kind::Send) && node.node(0) == Some(root) && node.is_method("[]="));
    !is_mutated && (!root.is_literal() || root.is(Kind::Hash))
}

fn is_unused(body: Node<'_>, argument: Node<'_>) -> bool {
    let is_name_unused = |argument: Node<'_>| {
        let source = argument.source();
        let name = source.strip_prefix('*').unwrap_or(source);
        !body
            .descendants()
            .any(|node| node.is(Kind::Lvar) && node.source() == name)
    };
    if argument.is(Kind::Mlhs) {
        argument
            .descendants()
            .filter(|node| node.is_any(&[Kind::Arg, Kind::Restarg]))
            .all(is_name_unused)
    } else {
        is_name_unused(argument)
    }
}

fn message(prefer: &str, current: &str) -> String {
    format!("Use `{prefer}` instead of `{current}`")
}

fn check_each<'a>(cx: &Cx<'a>, found: &KeysOrValues<'a>) -> bool {
    let (Some(receiver), Some(selector)) = (found.receiver, found.call.loc_selector()) else {
        return false;
    };
    if is_allowed_receiver(cx, receiver) {
        return false;
    }
    let current = found.selector.join(found.call.range().end());
    let message = message(&found.prefer, current.source()) + ".";
    cx.add(found.selector.join(selector), message, |fix| {
        let dot = found.call.loc_dot().map_or("", Range::source);
        fix.replace(
            found.call,
            format!("{}{dot}{}", receiver.source(), found.prefer),
        );
    })
}

fn check_unused_arguments<'a>(cx: &Cx<'a>, block: Node<'a>) {
    let Some(selector) = block
        .send_node()
        .filter(|send| send.is_call() && send.child_count() == 2 && send.is_method("each"))
        .and_then(Node::loc_selector)
    else {
        return;
    };
    let arguments = block.args_node().map(Node::child_nodes).into_iter();
    let arguments: Vec<_> = arguments.flatten().collect();
    let ([key, value], Some(body)) = (arguments.as_slice(), block.body()) else {
        return;
    };
    let (prefer, unused, range) = match (is_unused(body, *key), is_unused(body, *value)) {
        (false, true) => {
            let range = key.range().end().join(value.range().end());
            ("each_key", value, range)
        }
        (true, false) => {
            let range = key.range().begin().join(value.range().begin());
            ("each_value", key, range)
        }
        _ => return,
    };
    let message = format!(
        "{} and remove the unused `{}` block argument.",
        message(prefer, "each"),
        unused.source()
    );
    cx.add(block, message, |fix| {
        fix.replace(selector, prefer);
        fix.remove(range);
    });
}

fn check_block_pass<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some(each) = node.parent().filter(|each| {
        each.child_count() == 3 && node.node(0).is_some_and(|name| name.is(Kind::Sym))
    }) else {
        return;
    };
    if let Some(found) = keys_or_values(each)
        && let Some(receiver) = found.receiver
        && let Some(selector) = each.loc_selector()
        && !is_allowed_receiver(cx, receiver)
    {
        let range = found.selector.join(selector.end());
        let message = message(&found.prefer, range.source()) + ".";
        cx.add(range, message, |fix| fix.replace(range, &found.prefer));
    }
}

impl<'a> Cop<'a> for HashEachMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::BlockPass) {
            check_block_pass(cx, node);
            return;
        }
        if !is_handleable(node) {
            return;
        }
        let found = node
            .send_node()
            .filter(|send| send.child_count() == 2)
            .and_then(keys_or_values);
        if !found.is_some_and(|found| check_each(cx, &found)) && node.is(Kind::Block) {
            check_unused_arguments(cx, node);
        }
    }
}

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["positive?", ">", "!=", "zero?", "=="],
    autocorrect: true,
    make: |_| Box::new(CollectionQuerying),
    ..CopDef::new("Style/CollectionQuerying")
};

struct CollectionQuerying;

fn count_call(node: Node<'_>) -> Option<(Node<'_>, bool)> {
    let receiver = node.receiver()?;
    let call = receiver.send_node().unwrap_or(receiver);
    let is_count = call.is_call() && call.receiver().is_some() && call.is_method("count");
    let has_block = match call.arguments().as_slice() {
        [] => receiver.is_any_block(),
        [argument] if argument.is(Kind::BlockPass) && !receiver.is_any_block() => true,
        _ => return None,
    };
    is_count.then_some((call, has_block))
}

fn replacement(node: Node<'_>, has_block: bool) -> Option<&'static str> {
    let number = match node.arguments().as_slice() {
        [] => None,
        [argument] if argument.is(Kind::Int) => Some(argument.child(0).int()?),
        _ => return None,
    };
    Some(match (node.method_name(), number, has_block) {
        ("positive?", None, true) | (">" | "!=", Some(0), true) => "any?",
        ("zero?", None, true) | ("==", Some(0), true) => "none?",
        ("==", Some(1), true) => "one?",
        (">", Some(1), true) => "many?",
        ("positive?", None, false) | (">" | "!=", Some(0), false) => "!empty?",
        ("zero?", None, false) | ("==", Some(0), false) => "empty?",
        _ => return None,
    })
}

fn is_receiver_of_call(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.is_call() && parent.loc_dot().is_some() && parent.receiver() == Some(node)
    })
}

fn correct<'a>(fix: &mut Corrector<'a>, node: Node<'a>, call: Node<'a>, replacement: &str) {
    let (Some(selector), Some(operator)) = (
        call.loc_selector(),
        node.loc_dot().or_else(|| node.loc_selector()),
    ) else {
        return;
    };
    if let Some(positive) = replacement.strip_prefix('!') {
        fix.insert_before(call, "!");
        fix.replace(selector, positive);
    } else {
        fix.replace(selector, replacement);
    }
    let range = operator.with_end(node.end_pos());
    fix.remove(with_surrounding_space(range, Space::LEFT));
}

impl<'a> Cop<'a> for CollectionQuerying {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((call, has_block)) = count_call(node) else {
            return;
        };
        let (Some(replacement), Some(selector)) =
            (replacement(node, has_block), call.loc_selector())
        else {
            return;
        };
        if (replacement == "many?" && !cx.all.active_support_extensions_enabled())
            || (replacement.starts_with('!') && is_receiver_of_call(node))
        {
            return;
        }
        cx.add(
            selector.with_end(node.end_pos()),
            format!("Use `{replacement}` instead."),
            |fix| correct(fix, node, call, replacement),
        );
    }
}

use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["first", "last", "[]"],
    autocorrect: true,
    make: |_| Box::new(Detect),
    ..CopDef::new("Performance/Detect")
};

crate::patterns! {
    INDEX = r"(send _ :[] (int $_))";
}

struct Detect;

fn preferred(cx: &Cx<'_>) -> String {
    let methods = cx
        .all
        .for_cop("Style/CollectionMethods")
        .get("PreferredMethods");
    methods
        .and_then(Value::as_map)
        .and_then(|methods| methods.get("detect"))
        .filter(|name| name.truthy())
        .map_or_else(|| "detect".to_owned(), ToString::to_string)
}

fn is_lazy(node: Node<'_>) -> bool {
    node.is_call() && node.is_method("lazy") && node.receiver().is_some()
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let receiver = node.receiver()?;
    let index = INDEX
        .captures(node)
        .and_then(|found| found[0].child().int());
    let is_indexed = matches!(index, Some(0 | -1));
    if !is_indexed && (node.is_method("[]") || node.has_arguments()) {
        return None;
    }
    let block = receiver.is(Kind::Block).then_some(receiver);
    let select = block.map_or(Some(receiver), Node::send_node)?;
    if !(select.is(Kind::Send) || (select.is(Kind::Csend) && !is_indexed))
        || !select.is_method_in(&["select", "find_all", "filter"])
        || select.receiver().is_some_and(is_lazy)
    {
        return None;
    }
    let is_selecting = match block {
        Some(block) => !select.has_arguments() && block.body().is_some(),
        None => select
            .first_argument()
            .is_some_and(|argument| argument.is(Kind::BlockPass)),
    };
    if !is_selecting {
        return None;
    }
    let is_last = node.is_method("last") || index == Some(-1);
    let preferred = preferred(cx);
    let better = if is_last {
        format!("reverse.{preferred}")
    } else {
        preferred
    };
    let (first, second) = (select.method_name(), node.method_name());
    let current = match index {
        Some(index) => format!("{first}[{index}]"),
        None => format!("{first}.{second}"),
    };
    let (selector, own) = (select.loc_selector()?, node.loc_selector()?);
    cx.add(
        selector.join(own),
        format!("Use `{better}` instead of `{current}`."),
        |fix| {
            fix.remove(own.with_begin(receiver.end_pos()));
            fix.replace(selector, &better);
        },
    );
    Some(())
}

impl<'a> Cop<'a> for Detect {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}

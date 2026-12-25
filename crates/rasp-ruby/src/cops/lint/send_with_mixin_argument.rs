use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["send", "public_send", "__send__"],
    autocorrect: true,
    make: |_| Box::new(SendWithMixinArgument),
    ..CopDef::new("Lint/SendWithMixinArgument")
};

struct SendWithMixinArgument;

fn mixin_call(node: Node<'_>) -> Option<(&str, String)> {
    let is_plain_receiver = |receiver: Node<'_>| receiver.is_any(&[Kind::Self_, Kind::Const]);
    if !node.receiver().is_none_or(is_plain_receiver) {
        return None;
    }
    let arguments = node.arguments();
    let (name, modules) = arguments.split_first()?;
    let method = match name.kind() {
        Kind::Sym => name.sym(0)?,
        Kind::Str => name.str_value()?,
        _ => return None,
    };
    let is_mixin = ["include", "prepend", "extend"].contains(&method);
    if !is_mixin || modules.is_empty() || !modules.iter().all(|module| module.is(Kind::Const)) {
        return None;
    }
    let names: Vec<_> = modules.iter().map(|module| module.source()).collect();
    Some((method, names.join(", ")))
}

fn is_statement(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    let is_same = |found: Option<Node<'_>>| found.is_some_and(|n| n.same(node));
    match parent.kind() {
        Kind::Begin | Kind::Kwbegin => true,
        Kind::Def | Kind::Defs => is_same(parent.body()) && !parent.is_endless(),
        Kind::Class
        | Kind::Module
        | Kind::Sclass
        | Kind::Block
        | Kind::Numblock
        | Kind::Itblock => is_same(parent.body()),
        Kind::If => !parent.is_ternary() && !is_same(parent.condition()),
        _ => false,
    }
}

impl<'a> Cop<'a> for SendWithMixinArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(((method, modules), selector)) = mixin_call(node).zip(node.loc_selector()) else {
            return;
        };
        let range = selector.join(node.range().end());
        let bad = range.source();
        let message = format!("Use `{method} {modules}` instead of `{bad}`.");
        cx.add(range, message, |fix| {
            let replacement = if is_statement(node) {
                format!("{method} {modules}")
            } else {
                format!("{method}({modules})")
            };
            fix.replace(range, replacement);
        });
    }
}

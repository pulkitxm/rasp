use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[">=", "!=", "==", "zero?", "empty?"],
    min_ruby: 24,
    autocorrect: true,
    make: |_| Box::new(FileEmpty),
    ..CopDef::new("Style/FileEmpty")
};

struct FileEmpty;

fn file_call<'a>(node: Node<'a>, methods: &[&str]) -> Option<(Node<'a>, Node<'a>)> {
    let class = node.receiver()?;
    let is_file = class.is_global_const("File") || class.is_global_const("FileTest");
    (node.is(Kind::Send) && node.child_count() == 3 && is_file && node.is_method_in(methods))
        .then(|| Some((class, node.first_argument()?)))
        .flatten()
}

fn is_negation(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.is_method("!")
}

fn negated_file_call<'a>(node: Node<'a>, methods: &[&str]) -> Option<(Node<'a>, Node<'a>)> {
    let call = if is_negation(node) && node.child_count() == 2 {
        node.receiver()?
    } else {
        node
    };
    file_call(call, methods)
}

fn emptiness_check<'a>(node: Node<'a>) -> Option<(Node<'a>, Node<'a>)> {
    const CONTENT: &[&str] = &["read", "binread"];
    let receiver = node.receiver()?;
    let method = node.method_name();
    if let Some(found) = file_call(node, &["zero?"]) {
        return Some(found);
    }
    if node.child_count() == 2 {
        return match method {
            "zero?" => file_call(receiver, &["size"]),
            "empty?" => file_call(receiver, CONTENT),
            _ => None,
        };
    }
    let argument = node.first_argument().filter(|_| node.child_count() == 3)?;
    let is_zero = argument.is(Kind::Int) && argument.child(0).int() == Some(0);
    let is_empty =
        argument.is(Kind::Str) && argument.child(0).bytes().is_some_and(<[u8]>::is_empty);
    if is_zero && matches!(method, "==" | ">=") {
        negated_file_call(receiver, &["size"])
    } else if is_empty && matches!(method, "==" | "!=") {
        negated_file_call(receiver, CONTENT)
    } else {
        None
    }
}

impl<'a> Cop<'a> for FileEmpty {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((class, argument)) = emptiness_check(node) else {
            return;
        };
        let replacement = format!("{}.empty?({})", class.source(), argument.source());
        cx.add(node, format!("Use `{replacement}` instead."), |fix| {
            let is_negated = node.receiver().is_some_and(is_negation);
            let bang = match node.method_name() {
                "==" if is_negated => "!",
                ">=" | "!=" if !is_negated => "!",
                _ => "",
            };
            fix.replace(node, format!("{bang}{replacement}"));
        });
    }
}

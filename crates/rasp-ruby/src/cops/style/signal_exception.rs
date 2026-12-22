use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Rescue],
    methods: &["raise", "fail"],
    autocorrect: true,
    make: |cx| {
        Box::new(SignalException {
            has_custom_fail: cx.root.is_some_and(has_custom_fail),
        })
    },
    ..CopDef::new("Style/SignalException")
};

struct SignalException {
    has_custom_fail: bool,
}

fn has_custom_fail(root: Node<'_>) -> bool {
    root.each_node()
        .any(|node| node.is_any_def() && node.is_method("fail"))
}

fn is_kernel_call(node: Node<'_>, name: &str) -> bool {
    node.is_method(name)
        && node
            .receiver()
            .is_none_or(|receiver| receiver.is_global_const("Kernel"))
}

fn kernel_calls<'a>(node: Node<'a>, name: &str) -> Vec<Node<'a>> {
    let mut found = Vec::new();
    collect_kernel_calls(node, name, &mut found);
    found
}

fn collect_kernel_calls<'a>(node: Node<'a>, name: &str, found: &mut Vec<Node<'a>>) {
    if node.is(Kind::Send) && is_kernel_call(node, name) {
        found.push(node);
    }
    if !node.is(Kind::Rescue) {
        for child in node.child_nodes() {
            collect_kernel_calls(child, name, found);
        }
    }
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>, message: &str) {
    let Some(selector) = node.loc_selector() else {
        return;
    };
    let preferred = if node.is_method("raise") {
        "fail"
    } else {
        "raise"
    };
    cx.add(selector, message, |fix| fix.replace(selector, preferred));
}

fn check_scope<'a>(cx: &Cx<'a>, node: Node<'a>, name: &str) {
    for call in kernel_calls(node, name) {
        if !cx.is_ignored_node(call) {
            check(cx, call, semantic_message(name));
            cx.ignore_node(call);
        }
    }
}

fn semantic_message(name: &str) -> &'static str {
    if name == "fail" {
        "Use `raise` instead of `fail` to rethrow exceptions."
    } else {
        "Use `fail` instead of `raise` to signal exceptions."
    }
}

impl<'a> Cop<'a> for SignalException {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let style = cx.style();
        if node.is(Kind::Rescue) {
            if style != "semantic" {
                return;
            }
            if let Some(body) = node.body() {
                check_scope(cx, body, "raise");
            }
            for handler in node.resbody_branches() {
                check_scope(cx, handler, "fail");
                for call in kernel_calls(handler, "raise") {
                    cx.ignore_node(call);
                }
            }
            return;
        }
        match style {
            "semantic" if is_kernel_call(node, "raise") && !cx.is_ignored_node(node) => {
                check(cx, node, semantic_message("raise"));
            }
            "only_raise" if is_kernel_call(node, "fail") && !self.has_custom_fail => {
                check(cx, node, "Always use `raise` to signal exceptions.");
            }
            "only_fail" if is_kernel_call(node, "raise") => {
                check(cx, node, "Always use `fail` to signal exceptions.");
            }
            _ => {}
        }
    }
}

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "attr",
        "clone",
        "dup",
        "exists?",
        "freeze",
        "gethostbyaddr",
        "gethostbyname",
        "iterator?",
    ],
    autocorrect: true,
    make: |_| Box::new(DeprecatedClassMethods),
    ..CopDef::new("Lint/DeprecatedClassMethods")
};

struct DeprecatedClassMethods;

fn preferred_accessor(argument: Node<'_>) -> &'static str {
    if argument.is(Kind::True) {
        "attr_accessor"
    } else {
        "attr_reader"
    }
}

fn check_attr<'a>(cx: &Cx<'a>, node: Node<'a>, name: Node<'a>, flag: Node<'a>) {
    let accessor = preferred_accessor(flag);
    let prefer = format!("{accessor} {}", name.source());
    cx.add(node, message(node.source(), &prefer), |fix| {
        if let Some(selector) = node.loc_selector() {
            fix.replace(selector, accessor);
        }
        fix.remove(name.range().end().join(flag.range().end()));
    });
}

fn message(current: &str, prefer: &str) -> String {
    format!("`{current}` is deprecated in favor of `{prefer}`.")
}

impl<'a> Cop<'a> for DeprecatedClassMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(selector) = node.loc_selector() else {
            return;
        };
        let arguments = node.arguments();
        let Some(receiver) = node.receiver() else {
            match (node.method_name(), arguments.as_slice()) {
                ("attr", &[name, flag]) if flag.kind().is_boolean() => {
                    check_attr(cx, node, name, flag);
                }
                ("iterator?", []) => {
                    let prefer = "block_given?";
                    cx.add(selector, message(selector.source(), prefer), |fix| {
                        fix.replace(selector, prefer);
                    });
                }
                _ => {}
            }
            return;
        };
        let range = node.range().begin().join(selector);
        let count = arguments.len();
        let prefer = match node.method_name() {
            "clone" | "dup" if receiver.is_global_const("ENV") && count == 0 => {
                format!("{}.to_h", receiver.source())
            }
            "freeze" if receiver.is_global_const("ENV") && count == 0 => "ENV".to_owned(),
            "exists?"
                if count == 1
                    && (receiver.is_global_const("File") || receiver.is_global_const("Dir")) =>
            {
                format!("{}.exist?", receiver.source())
            }
            name @ ("gethostbyaddr" | "gethostbyname") if receiver.is_global_const("Socket") => {
                let prefer = if name == "gethostbyaddr" {
                    "Addrinfo#getnameinfo"
                } else {
                    "Addrinfo.getaddrinfo"
                };
                cx.offense(range, message(range.source(), prefer));
                return;
            }
            _ => return,
        };
        cx.add(range, message(range.source(), &prefer), |fix| {
            fix.replace(range, &prefer);
        });
    }
}

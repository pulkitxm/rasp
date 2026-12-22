use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["open"],
    make: |_| Box::new(Open),
    ..CopDef::new("Security/Open")
};

struct Open;

fn is_safe(cx: &Cx<'_>, argument: Option<Node<'_>>) -> bool {
    let Some(argument) = argument else {
        cx.abort();
        return true;
    };
    match argument.kind() {
        Kind::Str => argument
            .child(0)
            .bytes()
            .is_some_and(|text| !text.is_empty() && !text.starts_with(b"|")),
        Kind::Dstr => is_safe(cx, argument.node(0)),
        Kind::Send if argument.is_method("+") => {
            let first = argument.receiver();
            if first.is_none_or(|first| first.is(Kind::Str)) {
                is_safe(cx, first)
            } else {
                false
            }
        }
        _ => false,
    }
}

impl<'a> Cop<'a> for Open {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let receiver = match node.receiver() {
            None => "Kernel#".to_owned(),
            Some(uri) if uri.is_global_const("URI") => format!("{}.", uri.source()),
            Some(_) => return,
        };
        let argument = node.first_argument();
        if argument.is_some()
            && !is_safe(cx, argument)
            && let Some(selector) = node.loc_selector()
        {
            cx.offense(
                selector,
                format!("The use of `{receiver}open` is a serious security risk."),
            );
        }
    }
}

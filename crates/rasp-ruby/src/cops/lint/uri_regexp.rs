use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["regexp"],
    autocorrect: true,
    make: |_| Box::new(UriRegexp),
    ..CopDef::new("Lint/UriRegexp")
};

struct UriRegexp;

impl<'a> Cop<'a> for UriRegexp {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((receiver, selector)) = node
            .receiver()
            .filter(|n| n.is_global_const("URI"))
            .zip(node.loc_selector())
        else {
            return;
        };
        let parser = if cx.ruby >= 34 {
            "RFC2396_PARSER"
        } else {
            "DEFAULT_PARSER"
        };
        let argument = node
            .first_argument()
            .map_or_else(String::new, |argument| format!("({})", argument.source()));
        let preferred = format!("{}::{parser}.make_regexp{argument}", receiver.source());
        let current = node.source();
        let message =
            format!("`{current}` is obsolete and should not be used. Instead, use `{preferred}`.");
        cx.add(selector, message, |fix| fix.replace(node, preferred));
    }
}

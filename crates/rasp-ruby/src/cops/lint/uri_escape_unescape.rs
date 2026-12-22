use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["escape", "encode", "unescape", "decode"],
    make: |_| Box::new(UriEscapeUnescape),
    ..CopDef::new("Lint/UriEscapeUnescape")
};

struct UriEscapeUnescape;

impl<'a> Cop<'a> for UriEscapeUnescape {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(receiver) = node.receiver().filter(|n| n.is_global_const("URI")) else {
            return;
        };
        let method = node.method_name();
        let replacements = if ["escape", "encode"].contains(&method) {
            "`CGI.escape`, `URI.encode_www_form` or `URI.encode_www_form_component`"
        } else {
            "`CGI.unescape`, `URI.decode_www_form` or `URI.decode_www_form_component`"
        };
        let colons = if receiver.namespace().is_some() {
            "::"
        } else {
            ""
        };
        cx.offense(
            node,
            format!(
                "`{colons}URI.{method}` method is obsolete and should not be used. Instead, use {replacements} depending on your specific use case."
            ),
        );
    }
}

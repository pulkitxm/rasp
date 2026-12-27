use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["constantize", "constants", "const_get", "safe_constantize"],
    make: |_| Box::new(ConstantsFromStrings),
    ..CopDef::new("Sorbet/ConstantsFromStrings")
};

struct ConstantsFromStrings;

impl<'a> Cop<'a> for ConstantsFromStrings {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let method = node.method_name();
        if let Some(selector) = node.loc_selector() {
            let message = format!(
                "Don't use `{method}`, it makes the code harder to understand, less editor-friendly, \
                 and impossible to analyze. Replace `{method}` with a case/when or a hash."
            );
            cx.offense(selector, message);
        }
    }
}

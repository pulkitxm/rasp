use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::ruby_regex::Regexp;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Class],
    make: |cx| {
        let allowed = cx.config.strings("AllowedNames").join("|");
        Box::new(ClassAndModuleCamelCase(Regexp::compile(&allowed, "")))
    },
    ..CopDef::new("Naming/ClassAndModuleCamelCase")
};

struct ClassAndModuleCamelCase(Result<Regexp, String>);

impl<'a> Cop<'a> for ClassAndModuleCamelCase {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(name) = node.loc_name().filter(|name| name.source().contains('_')) else {
            return;
        };
        match &self.0 {
            Ok(allowed)
                if allowed
                    .replace_all(name.source(), |_| String::new())
                    .contains('_') =>
            {
                cx.offense(name, "Use CamelCase for classes and modules.");
            }
            Ok(_) => {}
            Err(_) => cx.abort(),
        }
    }
}

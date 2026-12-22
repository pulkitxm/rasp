use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["source"],
    autocorrect: true,
    make: |_| Box::new(InsecureProtocolSource),
    ..CopDef::new("Bundler/InsecureProtocolSource")
};

struct InsecureProtocolSource;

impl<'a> Cop<'a> for InsecureProtocolSource {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let [source] = *node.arguments() else {
            return;
        };
        if node.receiver().is_some() {
            return;
        }
        let message = match (source.kind(), source.sym(0), source.str_value()) {
            (Kind::Sym, Some(name @ ("gemcutter" | "rubygems" | "rubyforge")), _) => format!(
                "The source `:{name}` is deprecated because HTTP requests are insecure. \
                 Please change your source to 'https://rubygems.org' if possible, \
                 or 'http://rubygems.org' if not."
            ),
            (Kind::Str, _, Some("http://rubygems.org"))
                if cx
                    .config
                    .get("AllowHttpProtocol")
                    .is_some_and(|allow| !allow.truthy()) =>
            {
                "Use `https://rubygems.org` instead of `http://rubygems.org`.".to_owned()
            }
            _ => return,
        };
        cx.add(source, message, |fix| {
            fix.replace(source, "'https://rubygems.org'");
        });
    }
}

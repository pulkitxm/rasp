use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["ruby2_keywords"],
    make: |_| Box::new(UselessRuby2Keywords),
    ..CopDef::new("Lint/UselessRuby2Keywords")
};

struct UselessRuby2Keywords;

fn is_definition_of(node: Node<'_>, name: &str) -> bool {
    if node.is(Kind::Def) {
        return node.is_method(name);
    }
    node.send_node().is_some_and(|send| {
        send.is(Kind::Send)
            && send.is_method("define_method")
            && send.child_count() == 3
            && send
                .node(2)
                .is_some_and(|symbol| symbol.is(Kind::Sym) && symbol.sym(0) == Some(name))
    })
}

fn find_definition<'a>(node: Node<'a>, name: &str) -> Option<Node<'a>> {
    for ancestor in node.ancestors() {
        let found = ancestor
            .child_nodes()
            .find(|child| is_definition_of(*child, name));
        if found.is_some() {
            return found;
        }
        if ancestor.is_any(&[Kind::Class, Kind::Module, Kind::Sclass]) {
            return None;
        }
    }
    None
}

fn needs_ruby2_keywords(definition: Node<'_>) -> bool {
    let arguments = definition.arguments();
    let has = |kinds: &[Kind]| arguments.iter().any(|argument| argument.is_any(kinds));
    has(&[Kind::Restarg]) && !has(&[Kind::Kwarg, Kind::Kwoptarg, Kind::Kwrestarg])
}

impl<'a> Cop<'a> for UselessRuby2Keywords {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(argument) = node.first_argument() else {
            return;
        };
        let (range, name, definition) = match argument.kind() {
            Kind::Def => (node.loc_selector(), argument.method_name(), Some(argument)),
            Kind::Sym => {
                let name = argument.sym(0).unwrap_or_default();
                (node.expr(), name, find_definition(node, name))
            }
            _ => return,
        };
        if let (Some(range), Some(definition)) = (range, definition)
            && !needs_ruby2_keywords(definition)
        {
            cx.offense(
                range,
                format!("`ruby2_keywords` is unnecessary for method `{name}`."),
            );
        }
    }
}

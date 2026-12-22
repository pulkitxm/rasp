use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["expand_path", "dirname"],
    min_ruby: 20,
    autocorrect: true,
    make: |_| Box::new(Dir),
    ..CopDef::new("Style/Dir")
};

struct Dir;

const MSG: &str = "Use `__dir__` to get an absolute path to the current file's directory.";

fn file_call_argument<'a>(node: Node<'a>, method: &str) -> Option<Node<'a>> {
    (node.is(Kind::Send)
        && node.child_count() == 3
        && node.is_method(method)
        && node.receiver()?.is_global_const("File"))
    .then(|| node.first_argument())
    .flatten()
}

fn is_dir_replacement(node: Node<'_>) -> bool {
    [("expand_path", "dirname"), ("dirname", "realpath")]
        .iter()
        .any(|(outer, inner)| {
            file_call_argument(node, outer)
                .and_then(|call| file_call_argument(call, inner))
                .is_some_and(|file| file.is(Kind::Str) && file.source() == "__FILE__")
        })
}

impl<'a> Cop<'a> for Dir {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_dir_replacement(node) {
            cx.add(node, MSG, |fix| fix.replace(node, "__dir__"));
        }
    }
}

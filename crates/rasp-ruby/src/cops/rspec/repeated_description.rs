use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::repeated::repeated_groups;
use crate::cops::rspec::scope::find_in_scope;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| Box::new(RepeatedDescription),
    ..CopDef::new("RSpec/RepeatedDescription")
};

struct RepeatedDescription;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if !language.is_example_group(node) {
        return;
    }
    let mut examples = find_in_scope(language, node, |inner| language.is_example(inner));
    examples.retain(|example| example.send_node().is_some_and(Node::has_arguments));
    let (its, others): (Vec<_>, Vec<_>) = examples
        .into_iter()
        .partition(|example| example.is_method("its"));
    let message = "Don't repeat descriptions within an example group.";
    let definitions = others.into_iter().filter_map(Node::send_node);
    for definition in repeated_groups(definitions, Node::arguments).concat() {
        cx.offense(definition, message);
    }
    for example in repeated_groups(its, |example| example).concat() {
        cx.offense(example, message);
    }
}

impl<'a> Cop<'a> for RepeatedDescription {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}

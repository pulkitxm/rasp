use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::{EXAMPLE_GROUPS, EXAMPLES, INCLUDES, Language};
use crate::cops::rspec::place::has_own_lines;
use crate::cops::rspec::scope::{is_inside_def, is_inside_example};
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyExampleGroup),
    ..CopDef::new("RSpec/EmptyExampleGroup")
};

struct EmptyExampleGroup;

struct Examples<'a>(&'a Language);

impl Examples<'_> {
    fn is_example_or_group(&self, node: Node<'_>) -> bool {
        node.send_node().is_some_and(|call| {
            node.is(Kind::Block)
                && self
                    .0
                    .is_rspec_call(call, EXAMPLES.or(EXAMPLE_GROUPS).or(INCLUDES))
        }) || self.0.is_own_call(node, EXAMPLES.or(INCLUDES))
    }

    fn is_direct(&self, node: Node<'_>) -> bool {
        self.is_example_or_group(node)
            || (node.is(Kind::Block)
                && !self.0.is_hook(node)
                && node.body().is_some_and(|body| self.are_in(body)))
    }

    fn are_in_branches(&self, node: Node<'_>) -> bool {
        node.is_any(&[Kind::If, Kind::Case])
            && node
                .branches()
                .into_iter()
                .flatten()
                .any(|branch| self.are_in(branch))
    }

    fn are_in(&self, node: Node<'_>) -> bool {
        self.is_direct(node)
            || self.are_in_branches(node)
            || (node.is(Kind::Begin)
                && node
                    .child_nodes()
                    .any(|child| self.is_direct(child) || self.are_in_branches(child)))
    }

    fn are_in_conditionals(&self, body: Node<'_>) -> bool {
        body.is_any(&[Kind::Begin, Kind::Case])
            && body.descendants().any(|node| self.are_in_branches(node))
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let language = Language::of(cx);
    if !language.is_example_group(node) || is_inside_def(node) || is_inside_example(language, node)
    {
        return None;
    }
    let examples = Examples(language);
    let has_examples = node
        .body()
        .is_some_and(|body| examples.are_in_conditionals(body) || examples.are_in(body));
    if !has_examples {
        cx.add(node.send_node()?, "Empty example group detected.", |fix| {
            if has_own_lines(node) && (node.body().is_none() || !cx.keeps_code()) {
                fix.remove(by_whole_lines(node, true));
            }
        });
    }
    Some(())
}

impl<'a> Cop<'a> for EmptyExampleGroup {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}

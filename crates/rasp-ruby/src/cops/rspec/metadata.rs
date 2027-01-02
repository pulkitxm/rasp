use rustc_hash::FxHashSet;

use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::rspec::language::{EXAMPLES, HOOKS, Language, SPEC_GROUPS, is_rspec};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::{Side, Space, with_surrounding_comma, with_surrounding_space};

#[derive(Debug)]
pub struct Metadata<'a> {
    pub owner: Node<'a>,
    pub symbols: Vec<Node<'a>>,
    pub hash: Option<Node<'a>>,
}

impl<'a> Metadata<'a> {
    fn new(call: Node<'a>) -> Self {
        let mut symbols: Vec<_> = call.arguments().into_iter().skip(1).collect();
        let hash = symbols.pop_if(|last| last.is(Kind::Hash));
        Self {
            owner: call,
            symbols,
            hash,
        }
    }
}

impl Metadata<'_> {
    #[must_use]
    pub fn names_are_unique(&self) -> bool {
        let pairs = self.hash.map(Node::pairs).unwrap_or_default();
        let has_only_pairs = self
            .hash
            .is_none_or(|hash| hash.child_nodes().all(|child| child.is(Kind::Pair)));
        let keys = pairs.iter().filter_map(|pair| pair.key());
        let mut names = FxHashSet::default();
        has_only_pairs
            && self
                .symbols
                .iter()
                .copied()
                .filter(|symbol| symbol.is(Kind::Sym))
                .chain(keys)
                .all(|name| name.is(Kind::Sym) && names.insert(name.sym(0)))
    }
}

fn configured_variable(node: Node<'_>) -> Option<&str> {
    let call = node.send_node()?;
    if !call.is(Kind::Send)
        || !call.is_method("configure")
        || call.has_arguments()
        || !is_rspec(call.receiver())
    {
        return None;
    }
    match node.args_node()?.child_nodes().collect::<Vec<_>>()[..] {
        [argument] if argument.is(Kind::Arg) => argument.sym(0),
        _ => None,
    }
}

fn is_variable(node: Node<'_>, name: &str) -> bool {
    node.is(Kind::Lvar) && node.sym(0) == Some(name)
}

#[must_use]
pub fn metadata_of<'a>(cx: &Cx<'a>, node: Node<'a>) -> Vec<Metadata<'a>> {
    if !node.is(Kind::Block) {
        return Vec::new();
    }
    let language = Language::of(cx);
    let mut calls = Vec::new();
    if let Some(variable) = configured_variable(node) {
        calls.extend(node.each_node().filter(|call| {
            call.is(Kind::Send)
                && language.has(call.method_name(), HOOKS)
                && call
                    .receiver()
                    .is_some_and(|receiver| is_variable(receiver, variable))
        }));
    }
    calls.extend(node.send_node().filter(|call| {
        language.is_rspec_call(*call, SPEC_GROUPS)
            || (language.is_rspec_call(*call, EXAMPLES) || language.is_rspec_call(*call, HOOKS))
    }));
    calls
        .into_iter()
        .filter(|call| call.has_arguments())
        .map(Metadata::new)
        .collect()
}

fn is_only_element(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        if parent.is(Kind::Hash) {
            parent.child_count() == 1 && (parent.is_braces() || is_only_element(parent))
        } else {
            parent.arguments().len() == 1
        }
    })
}

#[must_use]
pub fn removable_range(node: Node<'_>) -> Option<Range<'_>> {
    let spaced = with_surrounding_space(node, Space::LEFT);
    let range = with_surrounding_comma(spaced, Side::Left);
    (range.source().starts_with(',') || is_only_element(node)).then_some(range)
}

pub fn remove_with_preceding_comma<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    if let Some(range) = removable_range(node) {
        fix.remove(range);
    }
}

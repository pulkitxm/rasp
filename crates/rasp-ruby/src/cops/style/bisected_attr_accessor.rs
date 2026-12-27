use std::collections::HashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::place::has_own_lines;
use crate::cops::shared::visibility_help::node_visibility;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{by_whole_lines, spaces};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Sclass, Kind::Class],
    after: &[Kind::Module, Kind::Sclass, Kind::Class],
    autocorrect: true,
    make: |_| Box::new(BisectedAttrAccessor::default()),
    ..CopDef::new("Style/BisectedAttrAccessor")
};

#[derive(Default)]
struct BisectedAttrAccessor<'a> {
    rewrites: HashMap<u32, Vec<Vec<Rewrite<'a>>>>,
}

struct Rewrite<'a> {
    node: Node<'a>,
    bisected: Vec<Node<'a>>,
    rest: Vec<&'a str>,
}

struct Macro<'a> {
    node: Node<'a>,
    attributes: Vec<Node<'a>>,
}

impl<'a> Macro<'a> {
    fn new(node: Node<'a>) -> Self {
        let mut attributes: Vec<Node<'a>> = Vec::new();
        for argument in node.arguments() {
            match attributes
                .iter_mut()
                .find(|other| other.source() == argument.source())
            {
                Some(other) => *other = argument,
                None => attributes.push(argument),
            }
        }
        Self { node, attributes }
    }

    fn is_writer(&self) -> bool {
        self.node.is_method("attr_writer")
    }

    fn attribute(&self, name: &str) -> Option<Node<'a>> {
        self.attributes
            .iter()
            .copied()
            .find(|attribute| attribute.source() == name)
    }

    fn bisect(&self, names: &[&'a str]) -> Rewrite<'a> {
        Rewrite {
            node: self.node,
            bisected: names
                .iter()
                .filter_map(|name| self.attribute(name))
                .collect(),
            rest: self
                .attributes
                .iter()
                .map(|attribute| attribute.source())
                .filter(|name| !names.contains(name))
                .collect(),
        }
    }
}

fn macros_by_visibility(body: Option<Node<'_>>) -> Vec<(&str, Vec<Macro<'_>>)> {
    let nodes = match body {
        Some(body) if body.is(Kind::Send) => vec![body],
        Some(body) if !body.is(Kind::Def) => body.child_nodes().collect(),
        _ => Vec::new(),
    };
    let mut groups: Vec<(&str, Vec<Macro<'_>>)> = Vec::new();
    for node in nodes {
        if !node.is(Kind::Send) || !node.is_method_in(&["attr_reader", "attr_writer", "attr"]) {
            continue;
        }
        let visibility = node_visibility(node);
        match groups.iter_mut().find(|(name, _)| *name == visibility) {
            Some((_, macros)) => macros.push(Macro::new(node)),
            None => groups.push((visibility, vec![Macro::new(node)])),
        }
    }
    groups
}

fn bisected_names<'a>(macros: &[Macro<'a>]) -> Vec<&'a str> {
    let mut names = Vec::new();
    let readers = macros.iter().filter(|m| !m.is_writer());
    for attribute in readers.flat_map(|reader| &reader.attributes) {
        let name = attribute.source();
        let is_written = macros
            .iter()
            .any(|m| m.is_writer() && m.attribute(name).is_some());
        if is_written && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn has_a_type(node: Node<'_>, cx: &Cx<'_>) -> bool {
    let signature = node.left_sibling().node().filter(|above| {
        above.is_any_block()
            && above
                .child_nodes()
                .next()
                .is_some_and(|call| call.is(Kind::Send) && call.is_method("sig"))
    });
    let line = node.first_line();
    let comments = [line, line.saturating_sub(1)];
    signature.is_some()
        || comments.iter().any(|line| {
            cx.comment_at_line(*line)
                .is_some_and(|comment| comment.text().starts_with("#:"))
        })
}

fn is_safe(rewrites: &[Rewrite<'_>], cx: &Cx<'_>) -> bool {
    rewrites
        .iter()
        .all(|rewrite| has_own_lines(rewrite.node) && !has_a_type(rewrite.node, cx))
}

fn correct<'a>(fix: &mut Corrector<'a>, rewrite: &Rewrite<'a>) {
    let node = rewrite.node;
    let range = by_whole_lines(node, true);
    let is_writer = node.is_method("attr_writer");
    let rest = rewrite.rest.join(", ");
    let bisected: Vec<_> = rewrite.bisected.iter().map(|n| n.source()).collect();
    let accessor = format!("attr_accessor {}\n", bisected.join(", "));
    let indent = spaces(node.column());
    match (is_writer, rest.is_empty()) {
        (true, true) => fix.remove(range),
        (true, false) => fix.replace(node, format!("attr_writer {rest}")),
        (false, true) => fix.replace(range, format!("{indent}{accessor}")),
        (false, false) => {
            fix.insert_before(node, accessor);
            fix.replace(node, format!("{indent}attr_reader {rest}"));
        }
    }
}

impl<'a> Cop<'a> for BisectedAttrAccessor<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let mut groups = Vec::new();
        for (_, macros) in macros_by_visibility(node.body()) {
            let names = bisected_names(&macros);
            let mut rewrites = Vec::new();
            for rewrite in macros.iter().map(|m| m.bisect(&names)) {
                for attribute in &rewrite.bisected {
                    let name = attribute.source();
                    cx.offense(
                        *attribute,
                        format!("Combine both accessors into `attr_accessor {name}`."),
                    );
                }
                if !rewrite.bisected.is_empty() {
                    rewrites.push(rewrite);
                }
            }
            groups.push(rewrites);
        }
        self.rewrites.insert(node.id(), groups);
    }

    fn after_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for rewrites in self.rewrites.remove(&node.id()).unwrap_or_default() {
            if !rewrites.is_empty() && (!cx.keeps_code() || is_safe(&rewrites, cx)) {
                cx.correct(|fix| {
                    for rewrite in &rewrites {
                        correct(fix, rewrite);
                    }
                });
            }
        }
    }
}

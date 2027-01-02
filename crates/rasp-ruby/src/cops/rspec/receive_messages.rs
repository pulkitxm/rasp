use rustc_hash::FxHashMap;

use indexmap::IndexMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::place::has_own_lines;
use crate::cops::rspec::repeated::{line_list, other_lines};
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    autocorrect: true,
    make: |_| Box::new(ReceiveMessages),
    ..CopDef::new("RSpec/ReceiveMessages")
};

struct ReceiveMessages;

struct Stub<'a> {
    node: Node<'a>,
    object: Option<Node<'a>>,
    receiving: Node<'a>,
    message: &'a str,
    result: Node<'a>,
}

fn stub_of(node: Node<'_>) -> Option<Stub<'_>> {
    let allow = node.receiver().filter(|allow| is_own(*allow, &["allow"]))?;
    let receiving = only_argument(node).filter(|call| {
        node.is_method("to") && call.is(Kind::Send) && call.is_method("and_return")
    })?;
    let receive = receiving
        .receiver()
        .filter(|call| is_own(*call, &["receive"]))?;
    let message = only_argument(receive)
        .filter(|name| name.is(Kind::Sym))?
        .sym(0)?;
    let result = only_argument(receiving)?;
    let is_heredoc = result.is_any(&[Kind::Str, Kind::Dstr]) && result.is_heredoc();
    (!is_heredoc && !result.is(Kind::Splat) && node.is(Kind::Send)).then_some(Stub {
        node,
        object: allow.first_argument(),
        receiving,
        message,
        result,
    })
}

fn is_plain_key(message: &str) -> bool {
    let stem = message.strip_suffix(['?', '!']).unwrap_or(message);
    stem.contains(|c: char| c.is_ascii_alphanumeric() || c == '_')
        && !stem.starts_with(|c: char| c.is_ascii_digit())
        && stem.chars().all(|c| c.is_alphanumeric() || c == '_')
}

impl Stub<'_> {
    fn argument(&self) -> Option<String> {
        let result = self.result.source();
        let result = if self.result.is(Kind::Hash) && !self.result.is_braces() {
            format!("{{ {result} }}")
        } else {
            result.to_owned()
        };
        if is_plain_key(self.message) {
            Some(format!("{}: {result}", self.message))
        } else if self.message.contains(['\'', '\\']) {
            None
        } else {
            Some(format!("'{}': {result}", self.message))
        }
    }
}

fn without_repeated_messages(stubs: Vec<Stub<'_>>) -> Vec<Stub<'_>> {
    let mut lines: FxHashMap<&str, (usize, bool)> = FxHashMap::default();
    for stub in &stubs {
        let line = stub.node.first_line();
        let (first, is_on_one_line) = lines.entry(stub.message).or_insert((line, true));
        *is_on_one_line &= *first == line;
    }
    let mut stubs = stubs;
    stubs.retain(|stub| lines[stub.message].1);
    stubs
}

fn check_group<'a>(cx: &Cx<'a>, stubs: &[Stub<'a>]) {
    let nodes: Vec<_> = stubs.iter().map(|stub| stub.node).collect();
    let last_line = nodes
        .iter()
        .map(|node| node.first_line())
        .max()
        .unwrap_or(0);
    let are_neighbors = nodes
        .windows(2)
        .all(|pair| matches!(pair, [first, next] if first.right_sibling().node().is_some_and(|node| node.same(*next))));
    let arguments: Option<Vec<_>> = stubs.iter().map(Stub::argument).collect();
    let arguments = arguments
        .filter(|_| are_neighbors || !cx.keeps_code())
        .filter(|_| {
            nodes
                .iter()
                .all(|node| node.first_line() == last_line || has_own_lines(*node))
        })
        .map(|arguments| arguments.join(", "));
    for stub in stubs {
        let lines = other_lines(&nodes, stub.node);
        if lines.is_empty() {
            continue;
        }
        let message = format!(
            "Use `receive_messages` instead of multiple stubs on lines [{}].",
            line_list(&lines)
        );
        cx.add(stub.node, message, |fix| {
            let Some(arguments) = &arguments else {
                return;
            };
            if stub.node.first_line() == last_line {
                fix.replace(stub.receiving, format!("receive_messages({arguments})"));
            } else {
                fix.remove(by_whole_lines(stub.node, true));
            }
        });
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let mut groups: IndexMap<Option<Node<'a>>, Vec<Stub<'a>>> = IndexMap::new();
    for stub in node.child_nodes().filter_map(stub_of) {
        groups.entry(stub.object).or_default().push(stub);
    }
    for stubs in groups.into_values().filter(|stubs| stubs.len() > 1) {
        check_group(cx, &without_repeated_messages(stubs));
    }
}

impl<'a> Cop<'a> for ReceiveMessages {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}

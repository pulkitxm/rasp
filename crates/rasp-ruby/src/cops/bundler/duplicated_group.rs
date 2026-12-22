use crate::ast::{Child, Node, int_text};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::repeated_declaration::{grouped, report_repeated};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(DuplicatedGroup),
    ..CopDef::new("Bundler/DuplicatedGroup")
};

struct DuplicatedGroup;

fn value(argument: Node<'_>) -> String {
    match argument.child(0) {
        Child::Sym(name) if argument.is(Kind::Sym) => name.to_owned(),
        Child::Str(_) if argument.is(Kind::Str) => argument
            .str_value()
            .unwrap_or_else(|| argument.source())
            .to_owned(),
        Child::Int(digits) => int_text(digits),
        Child::Float(_) => argument
            .child(0)
            .float()
            .map_or_else(String::new, |number| {
                crate::config::Value::Float(number).to_string()
            }),
        _ if argument.is(Kind::Dstr) => argument.child_nodes().map(value).collect(),
        _ => argument.source().to_owned(),
    }
}

fn attribute(argument: Node<'_>) -> String {
    if !argument.is(Kind::Hash) {
        return value(argument);
    }
    let mut pairs: Vec<_> = argument.pairs().into_iter().map(Node::source).collect();
    pairs.sort_unstable();
    pairs.join(", ")
}

fn key(group: Node<'_>) -> String {
    let source = group
        .ancestors()
        .find(|block| {
            block.is(Kind::Block) && block.is_method_in(&["source", "git", "platforms", "path"])
        })
        .and_then(Node::send_node)
        .map(|send| {
            let argument = send.first_argument().map_or("", Node::source);
            format!("{}{argument}", send.method_name())
        });
    let mut attributes: Vec<_> = group.arguments().into_iter().map(attribute).collect();
    attributes.sort_unstable();
    format!("{}{}", source.unwrap_or_default(), attributes.concat())
}

impl<'a> Cop<'a> for DuplicatedGroup {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let groups = cx
            .root
            .into_iter()
            .flat_map(Node::each_node)
            .filter(|node| node.is(Kind::Send) && node.is_command("group"));
        for nodes in grouped(groups, key).values() {
            report_repeated(cx, nodes, |node, line| {
                let names: Vec<_> = node.arguments().into_iter().map(Node::source).collect();
                format!(
                    "Gem group `{}` already defined on line {line} of the Gemfile.",
                    names.join(", ")
                )
            });
        }
    }
}

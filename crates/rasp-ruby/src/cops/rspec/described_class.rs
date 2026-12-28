use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_own;
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::namespace;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(DescribedClass),
    ..CopDef::new("RSpec/DescribedClass")
};

struct DescribedClass;

const DEFINING: &[&str] = &["Class", "Module", "Struct"];
const EVALUATING: &[&str] = &[
    "class_eval",
    "module_eval",
    "instance_eval",
    "class_exec",
    "module_exec",
    "instance_exec",
];

type Path<'a> = Vec<Option<&'a str>>;

#[derive(Clone)]
struct Described<'a> {
    node: Node<'a>,
    full_name: Vec<Option<String>>,
}

fn described_constant(node: Node<'_>) -> Option<Node<'_>> {
    let call = node
        .send_node()
        .filter(|call| node.is(Kind::Block) && call.is(Kind::Send) && call.is_method("describe"))?;
    call.first_argument()
        .filter(|name| name.is(Kind::Const) && node.arguments().is_empty())
}

fn const_path(node: Node<'_>) -> Option<Path<'_>> {
    let name = Some(node.short_name());
    match node.namespace() {
        None => Some(vec![name]),
        Some(outer) if outer.is(Kind::Const) => {
            let mut path = const_path(outer).unwrap_or_default();
            path.push(name);
            Some(path)
        }
        Some(outer) if outer.is_any(&[Kind::Lvar, Kind::Cbase, Kind::Send]) => {
            Some(vec![None, name])
        }
        Some(_) => None,
    }
}

fn full_name(node: Node<'_>) -> Option<Vec<Option<String>>> {
    let path: Vec<_> = const_path(node)?
        .into_iter()
        .map(|name| name.map(ToOwned::to_owned))
        .collect();
    let outer: Vec<_> = namespace(node).into_iter().map(Some).collect();
    if outer.is_empty() || path.first().is_none_or(Option::is_none) {
        return Some(path);
    }
    let start = outer.len().saturating_sub(path.len());
    let shared = (start..outer.len())
        .find(|&shift| outer[shift..] == path[..outer.len() - shift])
        .unwrap_or(outer.len());
    let mut full = outer[..shared].to_vec();
    full.extend(path);
    Some(full)
}

impl<'a> Described<'a> {
    fn new(node: Node<'a>) -> Self {
        Self {
            node,
            full_name: full_name(node).unwrap_or_default(),
        }
    }

    fn is_meant_by(&self, node: Node<'a>) -> bool {
        node.is(Kind::Const)
            && !self.node.same(node)
            && node.short_name() == self.node.short_name()
            && !node
                .each_node()
                .any(|inner| is_own(inner, &["described_class"]) && !inner.has_arguments())
            && full_name(node).is_some_and(|name| name == self.full_name)
    }
}

fn is_defining_block(node: Node<'_>) -> bool {
    let Some(call) = node
        .send_node()
        .filter(|call| node.is(Kind::Block) && call.is(Kind::Send))
    else {
        return false;
    };
    let is_plain = |names: &[&str]| {
        call.receiver().is_some_and(|receiver| {
            receiver.is(Kind::Const)
                && receiver.namespace().is_none()
                && names.contains(&receiver.short_name())
        })
    };
    call.is_method_in(EVALUATING)
        || (call.is_method("new") && is_plain(DEFINING))
        || (call.is_method("define") && is_plain(&["Data"]))
}

struct Search<'a, 'c> {
    cx: &'c Cx<'a>,
    language: &'a Language,
    is_explicit: bool,
    skips_blocks: bool,
    only_static: bool,
}

impl<'a> Search<'a, '_> {
    fn is_scope_change(&self, node: Node<'a>) -> bool {
        node.is_any(&[Kind::Def, Kind::Class, Kind::Module])
            || is_defining_block(node)
            || (self.skips_blocks && node.is_any_block() && !self.language.is_rspec_block(node))
    }

    fn is_same_class(&self, node: Node<'a>, described: Node<'a>) -> bool {
        let group = described.parent().and_then(Node::parent);
        let Some(group) = group else {
            return false;
        };
        let is_named_otherwise = |block: &Node<'a>| {
            block.is_any_block()
                && self.language.is_example_group(*block)
                && block
                    .send_node()
                    .and_then(Node::first_argument)
                    .is_some_and(|name| !name.is_any(&[Kind::Str, Kind::Dstr]))
        };
        let mut inside = node.ancestors().take_while(|outer| !outer.same(group));
        let is_elsewhere = inside.any(|outer| {
            outer.is_any(&[Kind::InPattern, Kind::MatchPattern, Kind::MatchPatternP])
                || is_named_otherwise(&outer)
        });
        let is_plain = described.const_name().as_deref() == Some(described.source());
        !is_elsewhere && !group.source().contains("stub_const") && (is_plain || !self.is_explicit)
    }

    fn report(&self, node: Node<'a>, described: &Described<'a>) {
        let is_fixed = !self.cx.keeps_code() || self.is_same_class(node, described.node);
        let named = |node: Node<'_>| node.const_name().unwrap_or_default();
        if self.is_explicit {
            let replacement = named(described.node);
            let message = format!("Use `{replacement}` instead of `described_class`.");
            self.cx.add(node, message, |fix| {
                if is_fixed && node.receiver().is_none() && !node.has_arguments() {
                    fix.replace(node, replacement);
                }
            });
        } else {
            let message = format!("Use `described_class` instead of `{}`.", named(node));
            self.cx.add(node, message, |fix| {
                if is_fixed {
                    fix.replace(node, "described_class");
                }
            });
        }
    }

    fn run(&self, body: Node<'a>, constant: Node<'a>) {
        let mut described = vec![Described::new(constant)];
        let mut pending = vec![(body, 0)];
        while let Some((node, mut current)) = pending.pop() {
            if let Some(constant) = described_constant(node) {
                current = described.len();
                described.push(Described::new(constant));
            }
            let is_offending = if self.is_explicit {
                node.is(Kind::Send) && node.is_method("described_class")
            } else {
                described[current].is_meant_by(node)
            };
            if is_offending {
                self.report(node, &described[current]);
            }
            if !self.is_scope_change(node) && !(self.only_static && node.is(Kind::Const)) {
                pending.extend(node.child_nodes().rev().map(|child| (child, current)));
            }
        }
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let constant = described_constant(node)?;
    let body = node.body()?;
    let search = Search {
        cx,
        language: Language::of(cx),
        is_explicit: cx.is_style("explicit"),
        skips_blocks: cx.config.truthy("SkipBlocks"),
        only_static: cx
            .config
            .get("OnlyStaticConstants")
            .is_none_or(|own| own.truthy()),
    };
    search.run(body, constant);
    Some(())
}

impl<'a> Cop<'a> for DescribedClass {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}

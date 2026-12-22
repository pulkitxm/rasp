use crate::ast::{Child, LocKey, Node};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::is_blank_line;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::is_comment_line;
use std::cell::RefCell;
use std::collections::HashMap;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sclass, Kind::Class],
    autocorrect: true,
    incompatible: &[
        "Layout/EmptyLines",
        "Layout/EmptyLinesAroundAccessModifier",
        "Layout/EmptyLinesAroundClassBody",
        "Style/AccessModifierDeclarations",
        "Style/BisectedAttrAccessor",
        "Style/RedundantInitialize",
    ],
    make: |cx| Box::new(ClassStructure::new(cx)),
    ..CopDef::new("Layout/ClassStructure")
};

const VISIBILITIES: [&str; 3] = ["private", "protected", "public"];

struct ClassStructure {
    expected: Vec<String>,
    categories: Vec<(String, Vec<String>)>,
    positions: RefCell<HashMap<u32, Option<usize>>>,
}

struct Misplaced<'a> {
    node: Node<'a>,
    message: String,
    anchor: Option<Node<'a>>,
    group: Vec<Node<'a>>,
}

fn elements(node: Node<'_>) -> Vec<Node<'_>> {
    node.child_nodes()
        .flat_map(|child| {
            if child.is(Kind::Kwbegin) {
                elements(child)
            } else {
                vec![child]
            }
        })
        .collect()
}

fn is_call_naming(node: Node<'_>, methods: &[&str], name: &str) -> bool {
    node.is(Kind::Send)
        && node.receiver().is_none()
        && node.is_method_in(methods)
        && has_symbol_argument(node, name)
}

fn has_symbol_argument(node: Node<'_>, name: &str) -> bool {
    node.arguments()
        .iter()
        .any(|arg| arg.is(Kind::Sym) && arg.sym(0) == Some(name))
}

fn naming_sibling<'a>(node: Node<'a>, methods: &[&str]) -> Option<&'a str> {
    let siblings = node.right_siblings();
    let mut calls = siblings.into_iter().rev().filter_map(Child::node);
    calls
        .find(|&call| is_call_naming(call, methods, node.method_name()))
        .map(Node::method_name)
}

fn is_visibility_block(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 2
        && node.receiver().is_none()
        && node.is_method_in(&VISIBILITIES)
}

fn visibility(node: Node<'_>) -> &str {
    let inline = node.is(Kind::Def).then(|| {
        node.parent()
            .filter(|parent| {
                parent.is_adjacent_def_modifier() && parent.is_method_in(&VISIBILITIES)
            })
            .map(Node::method_name)
            .or_else(|| naming_sibling(node, &VISIBILITIES))
    });
    let block = || {
        let siblings = node.left_siblings();
        let mut calls = siblings.into_iter().rev().filter_map(Child::node);
        calls
            .find(|&call| is_visibility_block(call))
            .map(Node::method_name)
    };
    inline.flatten().or_else(block).unwrap_or("public")
}

fn humanized(node: Node<'_>) -> String {
    match node.kind() {
        Kind::Def if node.is_method("initialize") => "initializer".to_owned(),
        Kind::Def => format!("{}_methods", visibility(node)),
        Kind::Defs => {
            let modifiers = ["private_class_method", "public_class_method"];
            let modifier = naming_sibling(node, &modifiers).unwrap_or("public_class_method");
            format!("{modifier}s")
        }
        Kind::Casgn => "constants".to_owned(),
        Kind::Sclass => "class_singleton".to_owned(),
        kind => kind.name().to_owned(),
    }
}

fn is_private_constant(node: Node<'_>) -> bool {
    node.is(Kind::Casgn)
        && node.namespace().is_none()
        && node.parent().is_some_and(|parent| {
            parent.child_nodes().any(|call| {
                call.is(Kind::Send)
                    && call.is_method("private_constant")
                    && has_symbol_argument(call, node.short_name())
            })
        })
}

fn is_dynamic_constant(node: Node<'_>) -> bool {
    let is_frozen_literal = |value: Node<'_>| {
        value.is_method("freeze")
            && value
                .receiver()
                .is_some_and(Node::is_recursive_basic_literal)
    };
    node.is(Kind::Casgn)
        && node.namespace().is_none()
        && node
            .expression()
            .is_some_and(|value| value.is(Kind::Send) && !is_frozen_literal(value))
}

fn start_line(cx: &Cx<'_>, node: Node<'_>) -> usize {
    let mut start = node.first_line();
    for line in (1..start).rev() {
        if !cx.is_line_with_comment(line) {
            break;
        }
        if is_comment_line(cx.line(line)) {
            start = line;
        }
    }
    start
}

fn end_line(node: Node<'_>) -> usize {
    let heredocs = node.each_node().filter_map(|n| n.loc(LocKey::HeredocEnd));
    heredocs
        .map(|end| end.line())
        .fold(node.last_line(), usize::max)
}

fn range_with_comment<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Range<'a>> {
    let begin = cx.src.line_start(start_line(cx, node)).checked_sub(1)?;
    Some(cx.range(begin, cx.src.line_end(end_line(node))))
}

fn is_adjacent<'a>(cx: &Cx<'a>, first: Node<'a>, second: Node<'a>) -> bool {
    first
        .right_sibling()
        .node()
        .is_some_and(|next| next.same(second))
        && (end_line(first) + 1..start_line(cx, second)).all(|line| is_blank_line(cx, line))
}

fn is_directly_followed<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let line = end_line(node) + 1;
    !is_blank_line(cx, line)
        && (node.right_sibling().node().is_some() || is_comment_line(cx.line(line)))
}

fn separators<'a>(cx: &Cx<'a>, moved: &[Node<'a>]) -> Vec<Node<'a>> {
    let mut sorted = moved.to_vec();
    sorted.sort_by_key(|node| node.begin_pos());
    sorted
        .chunk_by(|&first, &second| is_adjacent(cx, first, second))
        .filter(|run| {
            run.last()
                .is_some_and(|&last| is_directly_followed(cx, last))
        })
        .filter_map(|run| {
            run.iter()
                .find(|&&node| is_blank_line(cx, start_line(cx, node) - 1))
        })
        .copied()
        .collect()
}

fn collapsing_nodes<'a>(cx: &Cx<'a>, misplaced: &[Misplaced<'a>]) -> Vec<Node<'a>> {
    let mut moved = Vec::new();
    let mut anchors = Vec::new();
    for item in misplaced {
        if item.group.is_empty() || !cx.is_enabled_at(item.node.range()) {
            continue;
        }
        anchors.extend(item.anchor);
        for &node in &item.group {
            if !moved.contains(&node) {
                moved.push(node);
            }
        }
    }
    let kept = separators(cx, &moved);
    moved.retain(|node| !anchors.contains(node) && !kept.contains(node));
    moved
}

fn move_group<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    item: &Misplaced<'a>,
    collapsing: &[Node<'a>],
) -> Option<()> {
    if item.group.is_empty() {
        return Some(());
    }
    let anchor = range_with_comment(cx, item.anchor?)?;
    for &node in item.group.iter().rev() {
        let range = range_with_comment(cx, node)?;
        fix.insert_before(anchor, range.source());
        let vacated = if collapsing.contains(&node) {
            let line = (1..=range.line())
                .rev()
                .find(|&line| !is_blank_line(cx, line))?;
            range.with_begin(cx.src.line_end(line))
        } else {
            range
        };
        fix.remove(vacated);
    }
    Some(())
}

impl ClassStructure {
    fn new(cx: &Cx<'_>) -> Self {
        let categories = cx.config.get("Categories").and_then(Value::as_map);
        Self {
            expected: cx.config.strings("ExpectedOrder"),
            categories: categories
                .into_iter()
                .flatten()
                .map(|(name, methods)| (name.clone(), methods.strings()))
                .collect(),
            positions: RefCell::default(),
        }
    }

    fn category(&self, name: &str) -> Option<&str> {
        self.categories
            .iter()
            .find(|(_, methods)| methods.iter().any(|method| method == name))
            .map(|(category, _)| category.as_str())
    }

    fn is_expected(&self, name: &str) -> bool {
        self.expected.iter().any(|expected| expected == name)
    }

    fn classify(&self, node: Node<'_>) -> String {
        match node.kind() {
            Kind::Block => node
                .send_node()
                .map(|send| self.classify(send))
                .unwrap_or_default(),
            Kind::Send => {
                let name = node.method_name();
                let key = self.category(name).unwrap_or(name);
                let scoped = if node.def_modifier().is_none() {
                    format!("{}_{key}", visibility(node))
                } else if name.ends_with("_class_method") {
                    format!("{name}s")
                } else {
                    format!("{name}_methods")
                };
                if self.is_expected(&scoped) {
                    scoped
                } else {
                    key.to_owned()
                }
            }
            _ => {
                let name = humanized(node);
                self.category(&name).map(str::to_owned).unwrap_or(name)
            }
        }
    }

    fn position(&self, node: Node<'_>) -> Option<usize> {
        if let Some(&position) = self.positions.borrow().get(&node.id()) {
            return position;
        }
        let class = self.classify(node);
        let position = self
            .expected
            .iter()
            .position(|expected| *expected == class)
            .filter(|_| !class.ends_with('=') && !is_private_constant(node));
        self.positions.borrow_mut().insert(node.id(), position);
        position
    }

    fn is_visibility_dependent(&self, node: Node<'_>) -> bool {
        if !node.is(Kind::Send) || node.def_modifier().is_some() {
            return node.is(Kind::Def);
        }
        let name = node.method_name();
        let key = self.category(name).unwrap_or(name);
        VISIBILITIES
            .iter()
            .any(|scope| self.is_expected(&format!("{scope}_{key}")))
    }

    fn anchor<'a>(&self, node: Node<'a>, position: usize) -> Option<Node<'a>> {
        let is_dependent = self.is_visibility_dependent(node);
        let siblings = node.left_siblings();
        siblings
            .into_iter()
            .rev()
            .map_while(Child::node)
            .take_while(|&sibling| {
                !is_dynamic_constant(sibling) && !(is_dependent && is_visibility_block(sibling))
            })
            .filter(|&sibling| self.position(sibling) > Some(position))
            .last()
    }

    fn group<'a>(&self, node: Node<'a>, position: usize) -> Vec<Node<'a>> {
        let siblings = node.right_siblings();
        let following = siblings
            .into_iter()
            .map_while(Child::node)
            .take_while(|&next| {
                self.position(next) == Some(position) && !is_dynamic_constant(next)
            });
        std::iter::once(node).chain(following).collect()
    }

    fn misplaced<'a>(&self, body: Node<'a>) -> Vec<Misplaced<'a>> {
        let mut out = Vec::new();
        let mut highest = 0;
        let mut previous = None;
        for node in elements(body) {
            let Some(position) = self.position(node) else {
                continue;
            };
            if position < highest && previous != Some(position) {
                let anchor = self
                    .anchor(node, position)
                    .filter(|_| !is_dynamic_constant(node));
                let (category, before) = (&self.expected[position], &self.expected[highest]);
                out.push(Misplaced {
                    node,
                    message: format!("`{category}` is supposed to appear before `{before}`."),
                    anchor,
                    group: anchor.map_or_else(Vec::new, |_| self.group(node, position)),
                });
            }
            highest = highest.max(position);
            previous = Some(position);
        }
        out
    }
}

impl<'a> Cop<'a> for ClassStructure {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(body) = node
            .body()
            .filter(|body| body.is_any(&[Kind::Begin, Kind::Kwbegin]))
        else {
            return;
        };
        let misplaced = self.misplaced(body);
        let collapsing = collapsing_nodes(cx, &misplaced);
        for item in misplaced.iter().rev() {
            cx.add(item.node, item.message.as_str(), |fix| {
                if move_group(cx, fix, item, &collapsing).is_none() {
                    cx.abort();
                }
            });
        }
    }
}

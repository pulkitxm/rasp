use rustc_hash::FxHashMap;

use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Casgn,
    ],
    autocorrect: true,
    make: |_| Box::<SwapValues<'_>>::default(),
    ..CopDef::new("Style/SwapValues")
};

type Variable<'a> = (Kind, Option<&'a str>);

#[derive(Default)]
struct SwapValues<'a> {
    last_reads: Option<FxHashMap<u32, usize>>,
    reads: Option<FxHashMap<Variable<'a>, (usize, usize)>>,
}

fn target(node: Node<'_>) -> String {
    if node.is(Kind::Casgn) {
        let prefix = if node.is_absolute_const() { "::" } else { "" };
        format!("{prefix}{}", node.const_name().unwrap_or_default())
    } else {
        node.sym(0).unwrap_or_default().to_owned()
    }
}

fn is_simple_assignment(node: Node<'_>) -> bool {
    node.kind().is_equals_asgn() && !node.is(Kind::Masgn)
}

impl<'a> SwapValues<'a> {
    fn is_read_after(&mut self, cx: &Cx<'a>, node: Node<'a>, swap_end: usize) -> bool {
        let last_reads = self.last_reads.get_or_insert_with(|| {
            let mut last_reads = FxHashMap::default();
            for variable in &cx.variables().all {
                for assignment in &variable.assignments {
                    let references = assignment.references.iter();
                    let last = if variable.is_captured_by_block {
                        Some(usize::MAX)
                    } else {
                        references.map(|reference| reference.begin_pos()).max()
                    };
                    last_reads.extend(last.map(|last| (assignment.node.id(), last)));
                }
            }
            last_reads
        });
        last_reads
            .get(&node.id())
            .is_some_and(|last| *last > swap_end)
    }

    fn is_read_elsewhere(&mut self, cx: &Cx<'a>, node: Node<'a>, swap_end: usize) -> bool {
        let kind = match node.kind() {
            Kind::Ivasgn => Kind::Ivar,
            Kind::Cvasgn => Kind::Cvar,
            Kind::Gvasgn => Kind::Gvar,
            _ => Kind::Const,
        };
        let reads = self.reads.get_or_insert_with(|| {
            let mut reads: FxHashMap<_, (usize, usize)> = FxHashMap::default();
            for found in cx.root.into_iter().flat_map(Node::each_node) {
                if found.is_any(&[Kind::Ivar, Kind::Cvar, Kind::Gvar, Kind::Const]) {
                    let begin = found.begin_pos();
                    let read = reads.entry((found.kind(), name(found)));
                    let (first, last) = read.or_insert((begin, begin));
                    *first = begin.min(*first);
                    *last = begin.max(*last);
                }
            }
            reads
        });
        reads
            .get(&(kind, name(node)))
            .is_some_and(|(first, last)| *first < node.begin_pos() || *last >= swap_end)
    }
}

fn name(node: Node<'_>) -> Option<&str> {
    node.sym(usize::from(node.is_any(&[Kind::Const, Kind::Casgn])))
}

impl<'a> Cop<'a> for SwapValues<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_in_sequence = node
            .parent()
            .is_some_and(|parent| parent.is_any(&[Kind::Begin, Kind::Kwbegin]));
        if !is_in_sequence {
            return;
        }
        let mut siblings = node.right_siblings();
        let (Some(Child::Node(x_assign)), Some(Child::Node(y_assign))) =
            (siblings.next(), siblings.next())
        else {
            return;
        };
        if !is_simple_assignment(x_assign) || !is_simple_assignment(y_assign) {
            return;
        }
        let value = |node: Node<'a>| node.expression().map_or("", Node::source);
        let (x, y) = (target(x_assign), value(x_assign));
        if x != value(node) || target(y_assign) != y || value(y_assign) != target(node) {
            return;
        }
        let replacement = format!("{x}, {y} = {y}, {x}");
        let message = format!(
            "Replace this and assignments at lines {} and {} with `{replacement}`.",
            x_assign.first_line(),
            y_assign.first_line()
        );
        cx.add(node, message, |fix| {
            let range = node.range().join(y_assign.range());
            let is_dropping = cx
                .tokens_within(range)
                .iter()
                .any(|token| token.is_comment() || token.kind == "tSTRING_END");
            let is_read = if node.is(Kind::Lvasgn) {
                self.is_read_after(cx, node, range.end_pos())
            } else {
                self.is_read_elsewhere(cx, node, range.end_pos())
            };
            if !is_dropping && !is_read {
                fix.replace(range, replacement);
            }
        });
    }
}

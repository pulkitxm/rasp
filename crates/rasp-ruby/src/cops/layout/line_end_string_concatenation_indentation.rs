use crate::alignment::correct;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr],
    autocorrect: true,
    make: |_| Box::new(LineEndStringConcatenationIndentation),
    ..CopDef::new("Layout/LineEndStringConcatenationIndentation")
};

struct LineEndStringConcatenationIndentation;

fn is_concatenation(node: Node<'_>) -> bool {
    node.is_multiline()
        && node
            .child_nodes()
            .all(|child| child.is_any(&[Kind::Str, Kind::Dstr]) && !child.is_multiline())
}

fn is_always_indented(node: Node<'_>) -> bool {
    node.parent().is_none_or(|parent| {
        parent.is_any(&[Kind::Block, Kind::Begin, Kind::Def, Kind::Defs, Kind::If])
    })
}

fn add<'a>(cx: &Cx<'a>, run: &[Node<'a>], target: usize, message: &str) {
    if let Some(&first) = run.first() {
        let delta = signed(target) - signed(first.column());
        cx.add(first, message, |fix| {
            for &part in run {
                correct(cx, fix, part, delta);
            }
        });
    }
}

fn check_aligned<'a>(cx: &Cx<'a>, base: usize, parts: &[Node<'a>], target: usize) {
    let mut base = base;
    for run in parts.chunk_by(|first, second| first.column() == second.column()) {
        let column = run.first().map_or(base, |first| first.column());
        if column != base && column != target {
            let message = "Align parts of a string concatenated with backslash.";
            add(cx, run, target, message);
        }
        base = column;
    }
}

impl<'a> Cop<'a> for LineEndStringConcatenationIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let children: Vec<_> = node.child_nodes().collect();
        let [first, second, rest @ ..] = children.as_slice() else {
            return;
        };
        if !is_concatenation(node) {
            return;
        }
        if cx.is_style("aligned") && !is_always_indented(node) {
            check_aligned(cx, first.column(), &children[1..], first.column());
            return;
        }
        let base = match node.parent().filter(|parent| parent.is(Kind::Pair)) {
            Some(pair) => pair.column(),
            None => first.range().source_line().indentation(),
        };
        let target = base + cx.indentation_width();
        if second.column() != target {
            let message = "Indent the first part of a string concatenated with backslash.";
            add(cx, &[*second], target, message);
        }
        check_aligned(cx, second.column(), rest, target);
    }
}

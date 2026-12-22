use crate::alignment::correct;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Send, Kind::Csend, Kind::Begin, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(ClosingParenthesisIndentation),
    ..CopDef::new("Layout/ClosingParenthesisIndentation")
};

struct ClosingParenthesisIndentation;

fn is_aligned(first: Node<'_>, elements: &[Node<'_>]) -> bool {
    let mut columns: Vec<_> = if first.is(Kind::Hash) {
        first.child_nodes().map(Node::column).collect()
    } else {
        elements.iter().map(|element| element.column()).collect()
    };
    columns.dedup();
    columns.len() == 1
}

fn expected_column<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    left: Range<'a>,
    right: Range<'a>,
    elements: &[Node<'a>],
) -> usize {
    let Some(&first) = elements.first() else {
        let candidates = [
            cx.line_indentation(left.line()),
            left.column(),
            node.column(),
        ];
        return if candidates.contains(&right.column()) {
            right.column()
        } else {
            candidates[0]
        };
    };
    let indentation = cx.line_indentation(first.first_line());
    if first.first_line() > left.line() {
        indentation.saturating_sub(cx.indentation_width())
    } else if is_aligned(first, elements) {
        left.column()
    } else {
        indentation
    }
}

impl<'a> Cop<'a> for ClosingParenthesisIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (node, elements) = match node.kind() {
            Kind::Begin => (node, node.child_nodes().collect()),
            Kind::Def | Kind::Defs => match node.args_node() {
                Some(arguments) => (arguments, node.arguments()),
                None => return,
            },
            _ => (node, node.arguments()),
        };
        let (Some(left), Some(right)) = (node.loc_begin(), node.loc_end()) else {
            return;
        };
        if !right.begins_its_line() {
            return;
        }
        let expected = expected_column(cx, node, left, right, &elements);
        let delta = signed(expected) - signed(right.column());
        if delta == 0 {
            return;
        }
        let message = if expected == left.column() {
            "Align `)` with `(`.".to_owned()
        } else {
            format!("Indent `)` to column {expected} (not {})", right.column())
        };
        cx.add(right, message, |fix| correct(cx, fix, right, delta));
    }
}

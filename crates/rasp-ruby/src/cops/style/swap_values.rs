use crate::ast::Child;
use crate::ast::Node;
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
    make: |_| Box::new(SwapValues),
    ..CopDef::new("Style/SwapValues")
};

struct SwapValues;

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

fn is_read_later<'a>(cx: &Cx<'a>, node: Node<'a>, swap_end: usize) -> bool {
    if node.is(Kind::Lvasgn) {
        return cx.variables().all.iter().any(|variable| {
            variable.assignments.iter().any(|assignment| {
                assignment.node.same(node)
                    && (variable.is_captured_by_block
                        || assignment
                            .references
                            .iter()
                            .any(|reference| reference.begin_pos() > swap_end))
            })
        });
    }
    let kind = match node.kind() {
        Kind::Ivasgn => Kind::Ivar,
        Kind::Cvasgn => Kind::Cvar,
        Kind::Gvasgn => Kind::Gvar,
        _ => Kind::Const,
    };
    let index = usize::from(kind == Kind::Const);
    let mut nodes = cx.root.into_iter().flat_map(Node::each_node);
    nodes.any(|found| {
        found.is(kind)
            && found.sym(index) == node.sym(index)
            && !(node.begin_pos()..swap_end).contains(&found.begin_pos())
    })
}

impl<'a> Cop<'a> for SwapValues {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_in_sequence = node
            .parent()
            .is_some_and(|parent| parent.is_any(&[Kind::Begin, Kind::Kwbegin]));
        if !is_in_sequence {
            return;
        }
        let siblings = node.right_siblings();
        let [Child::Node(x_assign), Child::Node(y_assign), ..] = siblings[..] else {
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
            if !is_dropping && !is_read_later(cx, node, range.end_pos()) {
                fix.replace(range, replacement);
            }
        });
    }
}

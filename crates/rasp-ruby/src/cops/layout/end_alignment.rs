use crate::alignment::align_end;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::end_alignment::*;
use crate::kind::Kind;
use crate::source::Range;
use crate::util::extract_rhs;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Module,
        Kind::Sclass,
        Kind::Csend,
        Kind::While,
        Kind::Case,
        Kind::CaseMatch,
        Kind::Class,
        Kind::If,
        Kind::Until,
        Kind::AndAsgn,
        Kind::Send,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Masgn,
        Kind::Casgn,
        Kind::OpAsgn,
        Kind::OrAsgn,
    ],
    autocorrect: true,
    make: |_| Box::new(EndAlignment),
    ..CopDef::new("Layout/EndAlignment")
};

struct EndAlignment;

fn is_break_before_keyword(whole: Range<'_>, rhs: Node<'_>) -> bool {
    rhs.first_line() > whole.line()
}

fn leading_node(node: Option<Node<'_>>) -> Option<Node<'_>> {
    let mut node = node?.first_part_of_call_chain();
    while let Some(inner) = node.filter(|n| n.is_any(&[Kind::Begin, Kind::Or, Kind::And])) {
        node = inner.child_nodes().next();
    }
    node
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>, variable: Range<'a>) {
    let Some(keyword) = node.loc_keyword() else {
        return;
    };
    let ranges = [
        ("keyword", keyword),
        ("start_of_line", start_line_range(node)),
        ("variable", variable),
    ];
    check_end_kw_alignment(cx, node, &ranges, |fix, style| {
        let target = match style {
            "keyword" => node.range(),
            "variable" => variable_target(node).range(),
            _ => start_line_range(node),
        };
        align_end(cx, fix, node, Some(target));
    });
}

fn check_assignment<'a>(cx: &Cx<'a>, outer: Node<'a>, inner: Node<'a>) {
    let Some(keyword) = inner.loc_keyword() else {
        return;
    };
    let whole = outer.range();
    let variable = if is_break_before_keyword(whole, inner) {
        keyword
    } else {
        cx.range(whole.begin_pos(), keyword.end_pos())
    };
    check(cx, inner, variable);
    cx.ignore_node(inner);
}

fn variable_target(node: Node<'_>) -> Node<'_> {
    if node.is_any(&[Kind::Case, Kind::CaseMatch])
        && node.is_argument()
        && let Some(parent) = node.parent()
        && parent.first_line() == node.first_line()
    {
        return parent;
    }
    let is_leading = |found: Option<Node<'_>>| found.is_some_and(|n| n.same(node));
    node.ancestors()
        .find(|ancestor| {
            if ancestor.is_assignment_or_similar() {
                is_leading(leading_node(extract_rhs(*ancestor)))
            } else {
                ancestor.is_call() && is_leading(leading_node(ancestor.last_argument()))
            }
        })
        .filter(|found| !is_break_before_keyword(found.range(), node))
        .unwrap_or(node)
}

impl<'a> Cop<'a> for EndAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let assigned = match node.kind() {
            Kind::Sclass | Kind::Class | Kind::Module => {
                node.parent().filter(|parent| parent.is_assignment())
            }
            Kind::Case | Kind::CaseMatch => node.parent().filter(|_| node.is_argument()),
            Kind::If if node.is_ternary() => return,
            Kind::If | Kind::While | Kind::Until => None,
            _ => {
                let inner = leading_node(extract_rhs(node)).filter(|rhs| {
                    rhs.is_any(&[
                        Kind::If,
                        Kind::While,
                        Kind::Until,
                        Kind::Case,
                        Kind::CaseMatch,
                    ]) && !(rhs.is(Kind::If) && rhs.is_ternary())
                });
                if let Some(inner) = inner {
                    check_assignment(cx, node, inner);
                }
                return;
            }
        };
        match (assigned, node.loc_keyword()) {
            (Some(parent), _) => check_assignment(cx, parent, node),
            (None, Some(keyword)) => check(cx, node, keyword),
            _ => {}
        }
    }
}

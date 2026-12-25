use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Masgn],
    autocorrect: true,
    make: |_| Box::new(TrailingUnderscoreVariable),
    ..CopDef::new("Style/TrailingUnderscoreVariable")
};

struct TrailingUnderscoreVariable;

type Unneeded<'a> = (Range<'a>, &'static str);

fn variable_name(variable: Node<'_>) -> Option<&str> {
    match variable.kind() {
        Kind::Lvasgn => variable.sym(0),
        Kind::Splat => variable.node(0)?.sym(0),
        _ => None,
    }
}

fn is_unused(cx: &Cx<'_>, variable: Node<'_>) -> bool {
    variable_name(variable).is_some_and(|name| {
        name == "_" || (name.starts_with('_') && !cx.config.truthy("AllowNamedUnderscoreVariables"))
    })
}

fn first_unused<'a>(cx: &Cx<'a>, variables: &[Node<'a>]) -> Option<Node<'a>> {
    let unused = variables
        .iter()
        .rev()
        .take_while(|variable| is_unused(cx, **variable))
        .last()?;
    let index = variables.iter().rposition(|other| other == unused)?;
    let has_splat_before = variables[..index]
        .iter()
        .any(|variable| variable.is(Kind::Splat));
    (!has_splat_before).then_some(*unused)
}

fn main_range<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    left: Node<'a>,
    variables: &[Node<'a>],
) -> Option<Unneeded<'a>> {
    let unused = first_unused(cx, variables)?;
    if unused.range() == variables.first()?.range() {
        if !node.is(Kind::Masgn) {
            return Some((left.range(), "_"));
        }
        let right = node.rhs()?;
        let is_open_list = right.is(Kind::Array) && !right.is_bracketed();
        let range = cx.range(left.begin_pos(), right.begin_pos());
        return Some((range, if is_open_list { "[" } else { "" }));
    }
    let range = if left.is_parenthesized() {
        cx.range(
            unused.begin_pos().saturating_sub(1),
            left.end_pos().saturating_sub(1),
        )
    } else {
        cx.range(unused.begin_pos(), node.loc_operator()?.begin_pos())
    };
    Some((range, ""))
}

fn unneeded_ranges<'a>(cx: &Cx<'a>, node: Node<'a>) -> Vec<Unneeded<'a>> {
    let left = if node.is(Kind::Masgn) {
        node.lhs()
    } else {
        Some(node)
    };
    let Some(left) = left else {
        return Vec::new();
    };
    let variables: Vec<_> = left.child_nodes().collect();
    let mut ranges: Vec<_> = variables
        .iter()
        .filter(|variable| variable.is(Kind::Mlhs))
        .flat_map(|variable| unneeded_ranges(cx, *variable))
        .collect();
    ranges.extend(main_range(cx, node, left, &variables));
    ranges
}

impl<'a> Cop<'a> for TrailingUnderscoreVariable {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for (range, replacement) in unneeded_ranges(cx, node) {
            let closing = if replacement == "[" { "]" } else { "" };
            let message = format!(
                "Do not use trailing `_`s in parallel assignment. Prefer \
                 `{}{replacement}{}{closing}`.",
                node.range().with_end(range.begin_pos()).source(),
                node.range().with_begin(range.end_pos()).source()
            );
            cx.add(range, message, |fix| {
                fix.replace(range, replacement);
                if !closing.is_empty() {
                    fix.insert_after(node, closing);
                }
            });
        }
    }
}

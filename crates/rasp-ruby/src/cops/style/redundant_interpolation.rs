use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(RedundantInterpolation),
    ..CopDef::new("Style/RedundantInterpolation")
};

struct RedundantInterpolation;

fn is_variable_interpolation(node: Node<'_>) -> bool {
    node.kind().is_variable() || node.kind().is_reference()
}

fn single_interpolation(node: Node<'_>) -> Option<Node<'_>> {
    let embedded = node.node(0)?;
    let is_embedded = node.parent().is_some_and(|parent| {
        parent.is(Kind::Dstr) || (parent.is(Kind::Array) && parent.is_percent_literal())
    });
    let is_interpolation = is_variable_interpolation(embedded) || embedded.is(Kind::Begin);
    (node.child_count() == 1 && is_interpolation && !is_embedded).then_some(embedded)
}

fn is_void(cx: &Cx<'_>, node: Option<Node<'_>>) -> bool {
    let Some(node) = node else {
        return false;
    };
    match node.kind() {
        Kind::Return | Kind::Break | Kind::Next | Kind::Redo | Kind::Retry => true,
        Kind::MatchPattern => cx.ruby >= 30,
        Kind::Begin | Kind::Kwbegin => is_void(cx, node.last_child().node()),
        Kind::If => is_void(cx, node.if_branch()) && is_void(cx, node.else_branch()),
        Kind::Rescue => is_void_rescue(cx, node),
        Kind::Ensure => is_void(cx, node.node(0)) || is_void(cx, node.node(1)),
        _ => false,
    }
}

fn is_void_rescue(cx: &Cx<'_>, node: Node<'_>) -> bool {
    if !is_void(cx, node.body()) {
        return false;
    }
    if node.has_else() {
        return is_void(cx, node.else_branch());
    }
    node.resbody_branches()
        .into_iter()
        .all(|resbody| is_void(cx, resbody.body()))
}

fn single_variable(embedded: Node<'_>) -> Option<Node<'_>> {
    embedded.node(0).filter(|first| {
        embedded.child_count() == 1
            && first.last_line() == embedded.last_line()
            && (is_variable_interpolation(*first)
                || (first.is(Kind::Send) && !first.is_operator_method()))
    })
}

fn correct_variable<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, variable: Node<'a>) {
    let mut suffix = ".to_s";
    if variable.is(Kind::Send)
        && let Some(first) = variable.first_argument()
        && !variable.is_parenthesized_call()
    {
        let Some(selector) = variable.loc_selector() else {
            cx.abort();
            return;
        };
        fix.replace(selector.end().join(first.range().begin()), "(");
        suffix = ").to_s";
    }
    let (whole, range) = (node.range(), variable.range());
    fix.remove(whole.with_end(range.begin_pos()));
    fix.replace(whole.with_begin(range.end_pos()), suffix);
}

fn correct_other<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, embedded: Node<'a>) {
    let (Some(begin), Some(end), Some(open), Some(close)) = (
        node.loc_begin(),
        node.loc_end(),
        embedded.loc_begin(),
        embedded.loc_end(),
    ) else {
        cx.abort();
        return;
    };
    fix.remove(begin);
    fix.remove(end);
    fix.replace(open, "(");
    fix.replace(close, ").to_s");
}

impl<'a> Cop<'a> for RedundantInterpolation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(embedded) = single_interpolation(node) else {
            return;
        };
        if is_void(cx, Some(embedded)) {
            return;
        }
        let message = "Prefer `to_s` over string interpolation.";
        cx.add(node, message, |fix| {
            if is_variable_interpolation(embedded) {
                fix.replace(node, format!("{}.to_s", embedded.source()));
            } else if let Some(variable) = single_variable(embedded) {
                correct_variable(cx, fix, node, variable);
            } else {
                correct_other(cx, fix, node, embedded);
            }
        });
    }
}

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::OpAsgn, Kind::Send, Kind::Csend],
    methods: &["*", "/", "**"],
    autocorrect: true,
    make: |_| Box::new(NumericOperationWithConstantResult),
    ..CopDef::new("Lint/NumericOperationWithConstantResult")
};

struct NumericOperationWithConstantResult;

const MSG: &str = "Numeric operation with a constant result detected.";

fn bare_method_name(node: Node<'_>) -> Option<&str> {
    (node.is_call() && node.child_count() == 2 && node.receiver().is_none())
        .then(|| node.method_name())
}

fn constant_result(left: &str, operation: &str, right: Node<'_>, name: Option<&str>) -> Option<u8> {
    if right.is(Kind::Int) && right.child(0).int() == Some(0) {
        match operation {
            "*" => Some(0),
            "**" => Some(1),
            _ => None,
        }
    } else {
        (name == Some(left) && operation == "/").then_some(1)
    }
}

fn check_send<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<()> {
    let right = node.node(2).filter(|_| node.child_count() == 3)?;
    let left = bare_method_name(node.receiver()?)?;
    let result = constant_result(left, node.method_name(), right, bare_method_name(right))?;
    cx.add(node, MSG, |fix| fix.replace(node, result.to_string()));
    Some(())
}

fn check_assignment<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<()> {
    let left = node.node(0).filter(|n| n.is(Kind::Lvasgn))?.sym(0)?;
    let right = node.node(2)?;
    let name = right.sym(0).filter(|_| right.is(Kind::Lvar));
    let result = constant_result(left, node.sym(1)?, right, name)?;
    cx.add(node, MSG, |fix| {
        fix.replace(node, format!("{left} = {result}"));
    });
    Some(())
}

impl<'a> Cop<'a> for NumericOperationWithConstantResult {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Send => check_send(cx, node),
            Kind::OpAsgn => check_assignment(cx, node),
            _ => None,
        };
    }
}

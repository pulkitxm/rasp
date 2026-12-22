use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    make: |_| Box::new(UnmodifiedReduceAccumulator),
    ..CopDef::new("Lint/UnmodifiedReduceAccumulator")
};

struct UnmodifiedReduceAccumulator;

fn is_lvar(node: Node<'_>, name: Option<&str>) -> bool {
    node.is(Kind::Lvar) && node.sym(0) == name
}

fn has_lvar_receiver(node: Node<'_>, name: Option<&str>) -> bool {
    node.is(Kind::Send) && node.receiver().is_some_and(|r| is_lvar(r, name))
}

fn interpolated_variable(node: Node<'_>) -> Option<Node<'_>> {
    let begin = node
        .node(0)
        .filter(|begin| node.is(Kind::Dstr) && node.child_count() == 1 && begin.is(Kind::Begin))?;
    begin
        .node(0)
        .filter(|value| begin.child_count() == 1 && value.kind().is_variable())
}

fn is_element_modified(node: Node<'_>, name: Option<&str>) -> bool {
    match node.kind() {
        Kind::Send => {
            let arguments = node.arguments();
            let is_passed_on = !node.is_method_in(&["[]", "[]="])
                && arguments.len() > 1
                && arguments
                    .iter()
                    .any(|argument| argument.each_node().any(|n| is_lvar(n, name)));
            is_passed_on
                || (has_lvar_receiver(node, name)
                    && arguments
                        .iter()
                        .any(|argument| argument.kind().is_variable() || argument.is(Kind::Send)))
        }
        Kind::Lvasgn => node.child_count() == 2 && node.sym(0) == name,
        kind => {
            kind.is_shorthand_asgn()
                && node.node(0).is_some_and(|target| {
                    target.is(Kind::Lvasgn) && target.child_count() == 1 && target.sym(0) == name
                })
        }
    }
}

fn uses_lvar(node: Node<'_>, name: Option<&str>) -> bool {
    is_lvar(node, name)
        || (node.is(Kind::Lvasgn) && node.sym(0) == name)
        || (has_lvar_receiver(node, name) && node.is_method("<<"))
        || interpolated_variable(node).is_some_and(|variable| is_lvar(variable, name))
}

fn is_foreign_value(node: Node<'_>, element: Option<&str>) -> Option<bool> {
    let is_foreign = |child: Child<'_>| match child {
        Child::None => None,
        Child::Sym(name) => Some(Some(name) != element),
        _ => Some(true),
    };
    let kind = node.kind();
    if kind.is_variable() || kind.is_equals_asgn() {
        is_foreign(node.child(0))
    } else if kind.is_shorthand_asgn() {
        node.node(0)
            .filter(|target| target.kind().is_equals_asgn() && target.child_count() == 1)
            .and_then(|target| is_foreign(target.child(0)))
    } else if node.is(Kind::Send) {
        let receiver = node
            .receiver()
            .filter(|r| r.kind().is_variable() && node.is_method("<<"));
        match receiver {
            Some(receiver) => is_foreign(receiver.child(0)),
            None => (node.child_count() == 2).then_some(true),
        }
    } else {
        interpolated_variable(node).and_then(|variable| is_foreign(variable.child(0)))
    }
}

fn is_acceptable_return(node: Node<'_>, element: Option<&str>) -> bool {
    let values: Vec<_> = node
        .each_node()
        .filter_map(|n| is_foreign_value(n, element))
        .collect();
    values.is_empty() || values.contains(&true)
}

fn return_values<'a>(block: Node<'a>, body: Node<'a>) -> Vec<Node<'a>> {
    let last = if body.is(Kind::Begin) {
        body.child_nodes().next_back()
    } else {
        Some(body)
    };
    let jumps = body
        .descendants()
        .filter(|node| node.is_any(&[Kind::Next, Kind::Break]))
        .filter(|node| node.ancestors().find(|n| n.is_any_block()) == Some(block))
        .filter_map(Node::first_argument);
    last.into_iter().chain(jumps).collect()
}

fn argument_names(block: Node<'_>) -> Option<(Option<&str>, Option<&str>)> {
    if block.is(Kind::Numblock) {
        return (block.child(1).int()? > 1).then_some((Some("_1"), Some("_2")));
    }
    match *block.argument_list() {
        [accumulator, element, ..] => Some((accumulator.sym(0), element.sym(0))),
        _ => None,
    }
}

fn is_accumulator_index(node: Node<'_>, accumulator: Option<&str>, element: Option<&str>) -> bool {
    has_lvar_receiver(node, accumulator)
        && (node.is_method("[]=")
            || (node.is_method("[]")
                && !node.arguments().iter().any(|arg| uses_lvar(*arg, element))))
}

impl<'a> Cop<'a> for UnmodifiedReduceAccumulator {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_reduce = node.send_node().is_some_and(Node::is_call)
            && node.is_method_in(&["reduce", "inject"])
            && !node.is(Kind::Itblock);
        let Some(body) = node.body().filter(|_| is_reduce) else {
            return;
        };
        let Some((accumulator, element)) = argument_names(node) else {
            return;
        };
        let method = node.method_name();
        let values = return_values(node, body);
        if let Some(index) = values
            .iter()
            .find(|value| is_accumulator_index(**value, accumulator, element))
        {
            let message = format!("Do not return an element of the accumulator in `{method}`.");
            cx.offense(*index, message);
            return;
        }
        if values.iter().any(|value| uses_lvar(*value, accumulator))
            || body.each_node().any(|n| is_element_modified(n, element))
        {
            return;
        }
        if body.is(Kind::Begin) && body.child_count() == 0 {
            cx.abort();
            return;
        }
        let message = format!(
            "Ensure the accumulator `{}` will be modified by `{method}`.",
            accumulator.unwrap_or_default()
        );
        for value in values {
            if !is_acceptable_return(value, element) {
                cx.offense(value, message.as_str());
            }
        }
    }
}

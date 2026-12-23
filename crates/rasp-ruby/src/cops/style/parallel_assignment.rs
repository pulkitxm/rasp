use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::rescue_node::is_rescue_modifier;
use crate::kind::Kind;
use crate::source::Range;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Masgn],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(ParallelAssignment),
    ..CopDef::new("Style/ParallelAssignment")
};

struct ParallelAssignment;

type Pair<'a> = (Node<'a>, Node<'a>);

fn getter_name(node: Node<'_>) -> Option<&str> {
    let is_getter = node.is(Kind::Send)
        && node.child_count() == 2
        && node.receiver().is_none_or(|r| r.is(Kind::Self_));
    is_getter.then(|| node.method_name())
}

fn is_same_value(first: Node<'_>, second: Node<'_>, adds_self: bool) -> bool {
    first == second
        || (adds_self && getter_name(first).is_some_and(|name| getter_name(second) == Some(name)))
}

fn assigned_name(target: Node<'_>) -> Option<&str> {
    match target.kind() {
        Kind::Casgn => target.sym(1),
        _ if target.child_count() == 1 => target.sym(0),
        _ => None,
    }
}

fn is_using_variable(value: Node<'_>, name: &str) -> bool {
    value.each_node().any(|node| match node.kind() {
        Kind::Const => node.sym(1) == Some(name),
        kind => kind.is_variable() && node.sym(0) == Some(name),
    })
}

fn is_calling(value: Node<'_>, target: Node<'_>, adds_self: bool) -> bool {
    let Some(name) = target.method_name().strip_suffix('=') else {
        return false;
    };
    let is_added = adds_self
        && value.receiver().is_none()
        && target.is_self_receiver()
        && getter_name(value) == Some(name);
    is_added
        || value.each_node().any(|node| {
            node.is(Kind::Send)
                && node.is_method(name)
                && node.receiver() == target.receiver()
                && (name != "[]" || node.arguments() == target.arguments())
        })
}

fn is_dependency(target: Node<'_>, value: Node<'_>, adds_self: bool) -> bool {
    assigned_name(target).is_some_and(|name| is_using_variable(value, name))
        || (target.is(Kind::Send)
            && target.is_assignment_method()
            && is_calling(value, target, adds_self))
}

fn valid_order<'a>(pairs: &[Pair<'a>], adds_self: bool) -> Option<Vec<Pair<'a>>> {
    let mut left: Vec<Pair<'a>> = Vec::new();
    for pair in pairs {
        if !left
            .iter()
            .any(|(target, value)| *target == pair.0 && is_same_value(*value, pair.1, adds_self))
        {
            left.push(*pair);
        }
    }
    let mut order = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let next = left.iter().enumerate().position(|(index, (target, _))| {
            left.iter().enumerate().all(|(other, (_, value))| {
                index == other || !is_dependency(*target, *value, adds_self)
            })
        })?;
        order.push(left.remove(next));
    }
    Some(order)
}

fn value_source(value: Node<'_>) -> String {
    let is_word = value.loc_begin().is_none()
        && value
            .parent()
            .is_some_and(|array| array.is_percent_literal());
    if is_word
        && value.is(Kind::Str)
        && let Some(text) = value.str_value()
    {
        format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
    } else if is_word
        && value.is(Kind::Sym)
        && let Some(name) = value.sym(0)
    {
        Value::Sym(name.to_owned()).inspect()
    } else {
        value.source().to_owned()
    }
}

fn correction<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    values: Node<'a>,
    order: &[Pair<'a>],
) -> Option<(Range<'a>, String)> {
    let lines: Vec<_> = order
        .iter()
        .map(|(target, value)| format!("{} = {}", target.source(), value_source(*value)))
        .collect();
    let offset = spaces(node.column());
    let indentation = cx.indentation(node);
    let plain = lines.join(&format!("\n{offset}"));
    let nested = lines.join(&format!("\n{indentation}"));
    if let Some(parent) = node
        .parent()
        .filter(|p| p.kind().is_basic_conditional() && p.is_modifier_form())
    {
        let modifier = parent.loc_keyword()?.with_end(parent.end_pos()).source();
        return Some((
            parent.range(),
            format!("{modifier}\n{indentation}{nested}\n{offset}end"),
        ));
    }
    let rescue = [node.parent(), values.parent()]
        .into_iter()
        .flatten()
        .find(|parent| parent.is(Kind::Rescue));
    let Some(resbody) = rescue
        .and_then(|rescue| rescue.node(1))
        .filter(|resbody| is_rescue_modifier(cx, *resbody))
    else {
        return Some((node.range(), plain));
    };
    let statement = values.parent()?.parent()?;
    let result = resbody.node(2)?.source();
    let text = if statement.parent().is_some_and(|p| p.is(Kind::Def)) {
        format!("{plain}\nrescue\n{offset}{result}")
    } else {
        format!("begin\n{indentation}{nested}\n{offset}rescue\n{indentation}{result}\n{offset}end")
    };
    Some((statement.range(), text))
}

impl<'a> Cop<'a> for ParallelAssignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if cx.is_part_of_ignored_node(node) {
            return;
        }
        let Some(values) = node.expression().and_then(|value| {
            if value.is(Kind::Rescue) {
                value.body()
            } else {
                Some(value)
            }
        }) else {
            return;
        };
        let targets = node.masgn_assignments();
        let elements: Vec<_> = values.child_nodes().collect();
        if !values.is(Kind::Array)
            || targets.len() == 1
            || targets.len() != elements.len()
            || targets
                .iter()
                .chain(&elements)
                .any(|element| element.is(Kind::Splat))
            || values.descendants().any(Node::is_heredoc)
        {
            return;
        }
        let pairs: Vec<_> = targets.into_iter().zip(elements).collect();
        if valid_order(&pairs, true).is_none() {
            return;
        }
        let range = node.range().with_end(values.end_pos());
        cx.add(range, "Do not use parallel assignment.", |fix| {
            let order = valid_order(&pairs, false);
            match order.and_then(|order| correction(cx, node, values, &order)) {
                Some((range, text)) => fix.replace(range, text),
                None => cx.abort(),
            }
        });
        cx.ignore_node(node);
    }
}

use std::cell::{LazyCell, OnceCell};

use indexmap::IndexSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::similar_names::SimilarNames;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::variables::{Assignment, Variable, Variables};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    may_change_code: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/RescueModifier",
    ],
    make: |_| Box::new(UselessAssignment),
    ..CopDef::new("Lint/UselessAssignment")
};

crate::regexes! {
    MODIFIER_KEYWORD = r"\A(?:if|unless|while|until)\b";
    AMBIGUOUS_ARGUMENT = r"\A(?:if|unless|while|until)\b|\A(?:\{|[/+-]\s|/=|\.\.)";
}

struct UselessAssignment;

fn is_in_loop_condition(assignment: Node<'_>, name: &str) -> bool {
    assignment
        .ancestors()
        .find(|node| node.kind().is_loop() || node.is_any_def())
        .filter(|node| !node.is_any_def() && !node.is(Kind::For))
        .and_then(Node::condition)
        .is_some_and(|condition| {
            condition
                .each_node()
                .any(|n| n.is(Kind::Lvar) && n.sym(0) == Some(name))
        })
}

fn is_sequential(assignment: Node<'_>) -> bool {
    std::iter::once(assignment)
        .chain(assignment.ancestors())
        .any(|node| {
            node.is(Kind::Lvasgn)
                && node.expression().is_some_and(|value| value.is(Kind::Array))
                && node.descendants().any(Node::is_assignment)
        })
}

fn is_uncorrectable(assignment: Node<'_>) -> bool {
    is_sequential(assignment)
        || assignment
            .parent()
            .is_some_and(|parent| parent.is_any(&[Kind::OrAsgn, Kind::AndAsgn]))
}

fn is_chained(node: Node<'_>) -> bool {
    node.expression().is_some_and(|value| {
        value.is(Kind::Lvasgn) || (node.is(Kind::Lvasgn) && value.is(Kind::Send))
    })
}

fn names_of_scope<'a>(variables: &Variables<'a>, scope: usize) -> SimilarNames<'a> {
    let nodes = variables.scopes[scope].nodes();
    let calls = nodes
        .into_iter()
        .filter(|n| n.is(Kind::Send) && n.receiver().is_none() && !n.has_arguments())
        .map(Node::method_name);
    let names: IndexSet<&str> = calls
        .chain(variables.of_scope(scope).map(|other| other.name))
        .collect();
    SimilarNames::new(names)
}

fn is_return_value<'a>(variables: &Variables<'a>, variable: &Variable<'a>, node: Node<'a>) -> bool {
    variables.scopes[variable.scope]
        .body()
        .and_then(|body| {
            if body.is(Kind::Begin) {
                body.last_child().node()
            } else {
                Some(body)
            }
        })
        .is_some_and(|value| value.same(node))
}

fn message<'a>(
    variables: &Variables<'a>,
    variable: &Variable<'a>,
    assignment: &Assignment<'a>,
    similar_name: impl FnOnce() -> Option<&'a str>,
) -> String {
    let name = variable.name;
    let advice = if assignment.is_multiple_assignment() {
        format!(" Use `_` or `_{name}` as a variable name to indicate that it won't be used.")
    } else if assignment.is_operator_assignment() {
        assignment
            .meta_assignment()
            .filter(|node| is_return_value(variables, variable, *node))
            .map_or_else(String::new, |node| {
                let operator = node.operator_text();
                let plain = operator.strip_suffix('=').unwrap_or(operator);
                format!(" Use `{plain}` instead of `{operator}`.")
            })
    } else {
        similar_name().map_or_else(String::new, |similar| format!(" Did you mean `{similar}`?"))
    };
    format!("Useless assignment to variable - `{name}`.{advice}")
}

fn call_requires_parentheses(node: Node<'_>) -> bool {
    if node.is_call() && node.is_prefix_not() {
        return true;
    }
    !(node.is_call() && node.is_assignment_method())
        && node.has_arguments()
        && !node.is_parenthesized()
        && !node.is_method("[]")
}

fn operand_requires_parentheses(value: Node<'_>) -> bool {
    let mut node = value;
    if node.is_any_block() {
        if !node.is_braces() {
            return true;
        }
        node = node.send_node().unwrap_or(node);
    }
    if node.is_call() || node.is_any(&[Kind::Yield, Kind::Super]) {
        return call_requires_parentheses(node);
    }
    if node.is_assignment() {
        return node.is(Kind::OpAsgn);
    }
    let is_operand = node.is_basic_literal()
        || node.kind().is_variable()
        || node.is_any(&[
            Kind::Const,
            Kind::Self_,
            Kind::Begin,
            Kind::Kwbegin,
            Kind::Zsuper,
            Kind::Array,
            Kind::Hash,
            Kind::Dstr,
            Kind::Dsym,
            Kind::Xstr,
            Kind::Regexp,
        ]);
    !is_operand
}

fn allows_rescue_modifier(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    match parent.kind() {
        Kind::If | Kind::While | Kind::Until | Kind::Case | Kind::CaseMatch => !parent
            .condition()
            .is_some_and(|condition| condition.same(node)),
        Kind::Begin
        | Kind::Kwbegin
        | Kind::Block
        | Kind::Numblock
        | Kind::Itblock
        | Kind::Def
        | Kind::Defs
        | Kind::Class
        | Kind::Module
        | Kind::Sclass
        | Kind::When
        | Kind::InPattern
        | Kind::For
        | Kind::Resbody
        | Kind::Ensure => true,
        _ => parent.is_assignment(),
    }
}

fn is_ambiguous_argument(node: Node<'_>, value: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    let pattern = match parent.kind() {
        Kind::Return | Kind::Break | Kind::Next => &MODIFIER_KEYWORD,
        Kind::Super | Kind::Yield => &AMBIGUOUS_ARGUMENT,
        Kind::Send | Kind::Csend if !parent.is_operator_method() && !parent.is_setter_method() => {
            &AMBIGUOUS_ARGUMENT
        }
        _ => return false,
    };
    !parent.is_parenthesized()
        && parent
            .first_argument()
            .is_some_and(|first| first.same(node))
        && pattern.is_match(value.source())
}

fn remove_assignment_part<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let Some((name, value)) = node.loc_name().zip(node.expression()) else {
        cx.abort();
        return;
    };
    let part = name.begin().join(value.range().begin());
    let requires_parentheses = if value.is(Kind::Rescue) {
        !allows_rescue_modifier(node)
    } else {
        is_ambiguous_argument(node, value)
    };
    if value.is(Kind::Array) && !value.is_bracketed() {
        fix.replace(part, "[");
        fix.insert_after(value, "]");
    } else if requires_parentheses {
        fix.replace(part, "(");
        fix.insert_after(value, ")");
    } else {
        fix.remove(part);
    }
}

fn correct_operator<'a>(fix: &mut Corrector<'a>, parent: Node<'a>) {
    if let Some(operator) = parent.loc_operator() {
        fix.remove(operator.end().adjust(-1, 0));
    }
    if let Some(value) = parent.expression()
        && operand_requires_parentheses(value)
    {
        fix.wrap(value, "(", ")");
    }
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, assignment: &Assignment<'a>, name: &str) {
    let node = assignment.node;
    let parent = node.parent();
    if let Some(parent) = parent.filter(|_| assignment.is_exception_assignment()) {
        let before = parent.node(0).map(Node::range).or(parent.loc_keyword());
        if let Some(before) = before {
            fix.remove(before.end().join(node.range().end()));
        }
    } else if assignment.is_multiple_assignment()
        || assignment.is_rest_assignment()
        || assignment.is_for_assignment()
    {
        fix.replace(node, "_");
    } else if let Some(parent) = parent.filter(|_| assignment.is_operator_assignment()) {
        correct_operator(fix, parent);
    } else if let Some(regexp) = node
        .node(0)
        .filter(|_| assignment.is_regexp_named_capture())
    {
        let group = format!("(?<{name}>");
        fix.replace(regexp, regexp.source().replacen(&group, "(?:", 1));
    } else {
        remove_assignment_part(cx, fix, node);
    }
}

fn check<'a>(
    cx: &Cx<'a>,
    variables: &Variables<'a>,
    variable: &Variable<'a>,
    assignment: &Assignment<'a>,
    similar_name: impl FnOnce() -> Option<&'a str>,
) {
    let node = assignment.node;
    if assignment.is_used(variable)
        || cx.is_part_of_ignored_node(node)
        || is_in_loop_condition(node, variable.name)
    {
        return;
    }
    let range = if assignment.is_regexp_named_capture() {
        node.node(0).map(Node::range)
    } else {
        node.loc_name()
    };
    if let Some(range) = range {
        cx.add(
            range,
            message(variables, variable, assignment, similar_name),
            |fix| {
                if !is_uncorrectable(node) {
                    correct(cx, fix, assignment, variable.name);
                }
            },
        );
    }
    if is_chained(node) {
        cx.ignore_node(node);
    }
}

impl<'a> Cop<'a> for UselessAssignment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let variables = cx.variables();
        for &scope in &variables.left {
            let names = LazyCell::new(|| names_of_scope(variables, scope));
            for variable in variables.of_scope(scope) {
                if variable.should_be_unused() {
                    continue;
                }
                let similar = OnceCell::new();
                for assignment in variable.assignments.iter().rev() {
                    check(cx, variables, variable, assignment, || {
                        *similar.get_or_init(|| names.find(variable.name))
                    });
                }
            }
        }
    }
}

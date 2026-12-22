use std::fmt::Write as _;

use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(IfWithSemicolon),
    ..CopDef::new("Style/IfWithSemicolon")
};

const LOWER_PRECEDENCE: &[Kind] = &[
    Kind::And,
    Kind::Or,
    Kind::If,
    Kind::Rescue,
    Kind::MatchPattern,
    Kind::MatchPatternP,
    Kind::While,
    Kind::Until,
    Kind::WhilePost,
    Kind::UntilPost,
];

struct IfWithSemicolon;

fn has_branch(node: Node<'_>, check: fn(Node<'_>) -> bool) -> bool {
    node.branches().into_iter().flatten().any(check)
}

fn is_newline_required(node: Node<'_>) -> bool {
    has_branch(node, |branch| {
        branch.is(Kind::Begin) || (branch.is(Kind::Return) && branch.has_arguments())
    })
}

fn has_masgn_or_block(node: Node<'_>) -> bool {
    has_branch(node, |branch| {
        branch.is(Kind::Masgn) || branch.is_any_block()
    })
}

fn needs_argument_parentheses(node: Node<'_>) -> bool {
    node.is_call()
        && !node.is_arithmetic_operation()
        && !node.is_setter_method()
        && !node.is_parenthesized()
        && node.has_arguments()
        && !node.is_method_in(&["[]", "[]="])
}

fn is_keyword_command(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Yield, Kind::Super, Kind::Defined])
        && node.has_arguments()
        && !node.is_parenthesized()
}

fn is_command_value(node: Node<'_>) -> bool {
    let node = node.send_node().unwrap_or(node);
    if is_command_assignment(node) {
        return true;
    }
    if node.is(Kind::Defined) {
        return false;
    }
    let is_binary_operator =
        node.is_call() && node.is_binary_operation() && node.loc_dot().is_none();
    is_keyword_command(node) || (!is_binary_operator && needs_argument_parentheses(node))
}

fn is_command_assignment(node: Node<'_>) -> bool {
    let value = if node.is_call() {
        node.last_argument()
    } else {
        node.expression()
    };
    let Some(value) = value.filter(|_| node.is_assignment()) else {
        return false;
    };
    if value.is(Kind::Array) && !value.is_bracketed() {
        return true;
    }
    if value.is(Kind::Rescue) {
        value.body().is_some_and(is_command_value)
    } else {
        is_command_value(value)
    }
}

fn is_bang_on_command(node: Node<'_>) -> bool {
    node.is_prefix_bang()
        && node.receiver().is_some_and(|receiver| {
            needs_argument_parentheses(receiver) || is_lower_precedence(receiver)
        })
}

fn is_lower_precedence(node: Node<'_>) -> bool {
    node.is_any(LOWER_PRECEDENCE)
        || (node.is(Kind::Send) && (node.is_prefix_not() || is_bang_on_command(node)))
        || is_command_assignment(node)
        || is_keyword_command(node)
}

fn operand(node: Node<'_>) -> String {
    if is_lower_precedence(node) {
        return format!("({})", node.source());
    }
    if needs_argument_parentheses(node)
        && let Some(selector) = node.loc_selector()
        && let Some(first) = node.first_argument()
    {
        let method = node.range().with_end(selector.end_pos());
        let arguments = node.range().with_begin(first.begin_pos());
        return format!("{}({})", method.source(), arguments.source());
    }
    node.source().to_owned()
}

fn is_operand_of_parent(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.kind().is_operator_keyword()
            || (parent.is_call()
                && !parent.is_prefix_not()
                && (parent
                    .receiver()
                    .is_some_and(|receiver| receiver.same(node))
                    || (parent.is_operator_method() && !parent.is_method_in(&["[]", "[]="]))))
    })
}

fn ternary(node: Node<'_>) -> String {
    let branch = |branch: Option<Node<'_>>| branch.map_or_else(|| "nil".to_owned(), operand);
    let condition = node.condition().map_or_else(String::new, |condition| {
        if condition.is_assignment() {
            format!("({})", condition.source())
        } else {
            operand(condition)
        }
    });
    let ternary = format!(
        "{condition} ? {} : {}",
        branch(node.node(1)),
        branch(node.node(2))
    );
    if is_operand_of_parent(node) {
        format!("({ternary})")
    } else {
        ternary
    }
}

fn with_elsif(node: Node<'_>) -> String {
    let source = |part: Option<Node<'_>>| part.map_or("", Node::source).to_owned();
    let mut text = format!(
        "if {}\n  {}\n",
        source(node.condition()),
        source(node.if_branch())
    );
    let mut branch = node.else_branch();
    while let Some(current) = branch {
        if current.is(Kind::If) {
            _ = writeln!(
                text,
                "elsif {}\n  {}",
                source(current.condition()),
                source(current.if_branch())
            );
            branch = current.else_branch();
        } else {
            _ = writeln!(text, "else\n  {}", current.source());
            branch = None;
        }
    }
    text + "end"
}

fn message(node: Node<'_>) -> String {
    let advice = if is_newline_required(node) {
        "use a newline"
    } else if node
        .else_branch()
        .is_some_and(|branch| branch.is_any(&[Kind::If, Kind::Begin]))
        || has_masgn_or_block(node)
    {
        "use `if/else`"
    } else {
        "use a ternary operator"
    };
    format!(
        "Do not use `{} {};` - {advice} instead.",
        node.keyword(),
        node.condition().map_or("", Node::source)
    )
}

impl<'a> Cop<'a> for IfWithSemicolon {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_modifier_form()
            || node.is_ternary()
            || node.parent().is_some_and(|parent| parent.is(Kind::If))
            || cx.is_part_of_ignored_node(node)
        {
            return;
        }
        let Some(semicolon) = node.loc(LocKey::Begin).filter(|begin| begin.is(";")) else {
            return;
        };
        cx.add(node, message(node), |fix| {
            if is_newline_required(node) || has_masgn_or_block(node) {
                fix.replace(semicolon, "\n");
            } else if node.else_branch().is_some_and(|branch| branch.is(Kind::If)) {
                fix.replace(node, with_elsif(node));
            } else {
                fix.replace(node, ternary(node));
            }
        });
        cx.ignore_node(node);
    }
}

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::reparse::{Reparse, Tree};
use crate::cops::shared::safe_assignment::{is_safe_assignment, is_safe_assignment_allowed};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| {
        Box::new(TernaryParentheses {
            reparse: Reparse::new(ToOwned::to_owned, without_parentheses),
        })
    },
    ..CopDef::new("Style/TernaryParentheses")
};

struct TernaryParentheses<'a> {
    reparse: Reparse<'a>,
}

fn without_parentheses(kind: Kind, mut children: Vec<Tree<'_>>) -> Tree<'_> {
    if kind == Kind::Begin && children.len() == 1 && matches!(children[0], Tree::Node(..)) {
        children.remove(0)
    } else {
        Tree::Node(kind, children)
    }
}

fn is_one_line_pattern_matching(cx: &Cx<'_>, condition: Node<'_>) -> bool {
    let kind = if cx.ruby >= 30 {
        Kind::MatchPatternP
    } else {
        Kind::MatchPattern
    };
    condition.is_parenthesized_call() && condition.node(0).is_some_and(|child| child.is(kind))
}

fn is_modifier_in_parentheses(condition: Node<'_>) -> bool {
    condition.is(Kind::Begin) && condition.node(0).is_some_and(Node::is_modifier_form)
}

fn is_complex(condition: Node<'_>) -> bool {
    match condition.kind() {
        Kind::Begin => condition.child_nodes().any(is_complex),
        Kind::Ivar
        | Kind::Gvar
        | Kind::Cvar
        | Kind::Lvar
        | Kind::Const
        | Kind::Defined
        | Kind::Yield => false,
        Kind::Send | Kind::Csend => condition.is_operator_method() && !condition.is_method("[]"),
        _ => true,
    }
}

fn is_offense(cx: &Cx<'_>, condition: Node<'_>) -> bool {
    if is_modifier_in_parentheses(condition) {
        return false;
    }
    if is_safe_assignment(condition) {
        return !is_safe_assignment_allowed(cx);
    }
    let is_required = match cx.style() {
        "require_parentheses_when_complex" => is_complex(condition),
        style => style == "require_parentheses",
    };
    is_required != condition.is(Kind::Begin)
}

fn message(cx: &Cx<'_>, condition: Node<'_>) -> &'static str {
    match cx.style() {
        "require_parentheses_when_complex" if condition.is(Kind::Begin) => {
            "Only use parentheses for ternary expressions with complex conditions."
        }
        "require_parentheses_when_complex" => {
            "Use parentheses for ternary expressions with complex conditions."
        }
        "require_parentheses" => "Use parentheses for ternary conditions.",
        _ => "Omit parentheses for ternary conditions.",
    }
}

fn is_below_ternary_precedence(child: Node<'_>) -> bool {
    (child.kind().is_operator_keyword() && child.is_semantic_operator())
        || (child.is(Kind::Send) && child.is_prefix_not())
}

fn is_parentheses_needed(send: Node<'_>) -> bool {
    (send.is_call() || send.is(Kind::Defined))
        && send.has_arguments()
        && !send.is_parenthesized()
        && (send.is_dot()
            || send.is_safe_navigation()
            || send
                .method_name()
                .starts_with(|c: char| c.is_ascii_alphabetic()))
}

fn parenthesize_arguments<'a>(fix: &mut Corrector<'a>, send: Node<'a>) {
    if let (Some(selector), Some(first), Some(last)) =
        (send.selector(), send.first_argument(), send.last_argument())
    {
        fix.replace(selector.end().with_end(first.begin_pos()), "(");
        fix.insert_after(last, ")");
    }
}

fn remove_parentheses<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, condition: Node<'a>) {
    let (Some(open), Some(close)) = (condition.loc_begin(), condition.loc_end()) else {
        return;
    };
    fix.remove(open);
    fix.remove(close);
    if !cx
        .last_token_of(condition)
        .is_some_and(|token| cx.has_space_after(token))
    {
        fix.insert_after(close, " ");
    }
    if let Some(send) = condition
        .last_child()
        .node()
        .filter(|send| is_parentheses_needed(*send))
    {
        parenthesize_arguments(fix, send);
    }
}

impl<'a> TernaryParentheses<'a> {
    fn is_removable(&mut self, cx: &Cx<'a>, condition: Node<'a>) -> bool {
        !is_safe_assignment(condition)
            && !condition.child_nodes().any(is_below_ternary_precedence)
            && !self
                .reparse
                .verified(cx, &[condition.range()], |fix, _: Range<'a>| {
                    remove_parentheses(cx, fix, condition);
                })
                .is_empty()
    }
}

impl<'a> Cop<'a> for TernaryParentheses<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(condition) = node.condition().filter(|_| node.is_ternary()) else {
            return;
        };
        if condition.source().rsplit('\n').next() == Some(")")
            || is_one_line_pattern_matching(cx, condition)
            || !is_offense(cx, condition)
        {
            return;
        }
        cx.add(node, message(cx, condition), |fix| {
            if !condition.is(Kind::Begin) {
                fix.wrap(condition, "(", ")");
            } else if self.is_removable(cx, condition) {
                remove_parentheses(cx, fix, condition);
            }
        });
    }
}

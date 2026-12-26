use crate::ast::Child;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::if_then_corrector::correct_to_if_then;
use crate::cops::shared::local_names::can_reorder;
use crate::cops::shared::open_end::has_open_end;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(OneLineConditional),
    ..CopDef::new("Style/OneLineConditional")
};

struct OneLineConditional;

const LOW_PRECEDENCE: &[Kind] = &[
    Kind::And,
    Kind::Or,
    Kind::If,
    Kind::Rescue,
    Kind::While,
    Kind::Until,
    Kind::WhilePost,
    Kind::UntilPost,
    Kind::MatchPattern,
    Kind::MatchPatternP,
];

fn is_multiline_needed(node: Node<'_>, else_branch: Node<'_>) -> bool {
    node.is_elsif_conditional()
        || (else_branch.is(Kind::Begin) && else_branch.child_nodes().count() >= 2)
}

fn needs_parentheses(node: Node<'_>) -> bool {
    let is_command = node.has_arguments() && !node.is_parenthesized_call();
    node.is_any(LOW_PRECEDENCE)
        || node.is_assignment()
        || (node.is_call() && is_command && !node.is_operator_method())
        || (node.is_keyword() && (node.is_prefix_not() || is_command))
        || has_open_end(node)
}

fn branch_source(branch: Child<'_>) -> String {
    match branch.node() {
        None => "nil".to_owned(),
        Some(node) if needs_parentheses(node) => format!("({})", node.source()),
        Some(node) => node.source().to_owned(),
    }
}

fn is_parent_tighter(node: Node<'_>, parent: Node<'_>) -> bool {
    let is_first = |first: Option<Node<'_>>| first.is_some_and(|first| first.same(node));
    match parent.kind() {
        Kind::And | Kind::Or => true,
        Kind::Send if parent.is_operator_method() => true,
        Kind::Send | Kind::Csend | Kind::Const | Kind::Casgn => is_first(parent.node(0)),
        Kind::If => parent.is_ternary() && is_first(parent.condition()),
        _ => false,
    }
}

fn ternary(node: Node<'_>) -> String {
    let [condition, first, second] = [0, 1, 2].map(|index| branch_source(node.child(index)));
    let text = format!("{condition} ? {first} : {second}");
    if node
        .parent()
        .is_some_and(|parent| is_parent_tighter(node, parent))
    {
        format!("({text})")
    } else {
        text
    }
}

impl<'a> Cop<'a> for OneLineConditional {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_modifier_form() || node.is_ternary() || node.is_elsif() || !node.is_single_line()
        {
            return;
        }
        let Some(else_branch) = node.else_branch() else {
            return;
        };
        if node
            .if_branch()
            .is_some_and(|branch| branch.is(Kind::Begin))
        {
            return;
        }
        let is_multiline =
            cx.config.truthy("AlwaysCorrectToMultiline") || is_multiline_needed(node, else_branch);
        let keyword = node.keyword();
        let suffix = format!("over single-line `{keyword}/then/else/end` constructs.");
        let message = if is_multiline {
            format!("Favor multi-line `{keyword}` {suffix}")
        } else {
            format!("Favor the ternary operator (`?:`) {suffix}")
        };
        cx.add(node, message, |fix| {
            let is_swapped = !is_multiline && node.is_unless();
            let changes_names = || !can_reorder(node, node.if_branch(), node.else_branch());
            if cx.is_part_of_ignored_node(node)
                || (cx.keeps_code() && is_swapped && changes_names())
            {
                return;
            }
            if is_multiline {
                correct_to_if_then(fix, node, cx.indentation_width());
            } else {
                fix.replace(node, ternary(node));
            }
            cx.ignore_node(node);
        });
    }
}

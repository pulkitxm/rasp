use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Block,
        Kind::Def,
        Kind::If,
    ],
    autocorrect: true,
    incompatible: &["Style/MissingElse"],
    make: |_| Box::new(GuardClause),
    ..CopDef::new("Style/GuardClause")
};

struct GuardClause;

#[derive(Clone, Copy, PartialEq)]
enum Guard {
    If,
    Else,
}

crate::regexes! {
    ONLY_CLOSING_AFTER_END = r"\A\s*(?:\z|[#;)\]}])";
}

const STATEMENT_PARENTS: &[Kind] = &[
    Kind::Begin,
    Kind::Kwbegin,
    Kind::Block,
    Kind::Numblock,
    Kind::Itblock,
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
    Kind::Ensure,
];

fn is_same(node: Node<'_>, other: Option<Node<'_>>) -> bool {
    other.is_some_and(|other| other.same(node))
}

fn is_rescue_modifier<'a>(cx: &Cx<'a>, resbody: Node<'a>) -> bool {
    resbody
        .loc_keyword()
        .and_then(|keyword| cx.first_token_of(keyword))
        .is_some_and(crate::tokens::Token::is_rescue_modifier)
}

fn is_statement<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    match parent.kind() {
        kind if STATEMENT_PARENTS.contains(&kind) => true,
        Kind::Def | Kind::Defs => !parent.is_endless(),
        Kind::Resbody => !is_rescue_modifier(cx, parent),
        Kind::Rescue => !parent
            .resbody_branches()
            .first()
            .is_some_and(|resbody| is_rescue_modifier(cx, *resbody)),
        Kind::If => !parent.is_ternary() && !is_same(node, parent.condition()),
        Kind::When | Kind::InPattern | Kind::While | Kind::Until | Kind::For => {
            is_same(node, parent.body())
        }
        Kind::Case | Kind::CaseMatch => is_same(node, parent.else_branch()),
        _ => false,
    }
}

fn is_assigned_variable_used(condition: Node<'_>, branch: Node<'_>) -> bool {
    let assigned: Vec<_> = condition
        .descendants_of(&[Kind::Lvasgn])
        .filter_map(|n| n.sym(0))
        .collect();
    !assigned.is_empty()
        && branch
            .descendants_of(&[Kind::Lvar])
            .any(|n| assigned.contains(&n.source()))
}

fn uses_variable_before_condition(node: Node<'_>, guard: Option<Guard>) -> bool {
    let (Some(condition), Some(branch)) = (node.condition(), guard_branch(node, guard)) else {
        return false;
    };
    let assigned = condition
        .is(Kind::Lvasgn)
        .then(|| condition.sym(0))
        .flatten();
    is_assigned_variable_used(condition, branch)
        || assigned.is_some_and(|name| {
            branch
                .descendants_of(&[Kind::Lvar])
                .any(|variable| variable.source() == name)
        })
}

fn is_accepted_form<'a>(cx: &Cx<'a>, node: Node<'a>, is_ending: bool) -> bool {
    let Some(condition) = node.condition() else {
        return true;
    };
    let is_accepted_else = if is_ending {
        node.has_else()
    } else {
        !node.has_else() || node.is_elsif()
    };
    node.is_modifier_form()
        || node.is_ternary()
        || node.is_elsif_conditional()
        || is_accepted_else
        || node
            .if_branch()
            .is_some_and(|branch| is_assigned_variable_used(condition, branch))
        || condition.is_multiline()
        || !is_statement(cx, node)
}

fn guard_clause(branch: Option<Node<'_>>) -> Option<Node<'_>> {
    let branch = branch?;
    if branch.kind().is_operator_keyword() {
        branch.rhs()?.match_guard_clause()
    } else {
        branch.match_guard_clause()
    }
}

fn heredoc_argument(node: Option<Node<'_>>) -> Option<Node<'_>> {
    let mut node = node?;
    while node.is(Kind::Begin) {
        node = node.node(0)?;
    }
    if node.is_heredoc() {
        return Some(node);
    }
    if !node.is_call() {
        return None;
    }
    node.arguments()
        .into_iter()
        .rev()
        .find_map(|argument| heredoc_argument(Some(argument)))
        .or_else(|| heredoc_argument(node.receiver()))
}

fn is_trivial(node: Node<'_>) -> bool {
    node.if_branch()
        .is_some_and(|branch| !branch.is_any(&[Kind::If, Kind::Begin]))
        && node.branches().into_iter().flatten().count() == 1
}

fn guard_branch(node: Node<'_>, guard: Option<Guard>) -> Option<Node<'_>> {
    if guard == Some(Guard::Else) {
        node.else_branch()
    } else {
        node.if_branch()
    }
}

fn has_code_after_end(node: Node<'_>) -> bool {
    node.loc_end().is_some_and(|end| {
        let rest = end.end().with_end(end.src.line_end(end.line()));
        !ONLY_CLOSING_AFTER_END.is_match(rest.source())
    })
}

fn remove_whole_lines<'a>(fix: &mut Corrector<'a>, range: Range<'a>) {
    fix.remove(by_whole_lines(range, true));
}

fn remove_end<'a>(fix: &mut Corrector<'a>, end: Range<'a>) {
    if by_whole_lines(end, false).source().strip_ws() == end.source() {
        remove_whole_lines(fix, end);
    } else {
        fix.remove(end);
    }
}

fn correct_heredoc<'a>(
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    heredoc_end: Range<'a>,
    guard: Option<Guard>,
) -> Option<()> {
    remove_end(fix, node.loc_end()?);
    let Some(keyword) = node.loc_else() else {
        return Some(());
    };
    let leave = if guard == Some(Guard::Else) {
        node.if_branch()
    } else {
        node.else_branch()
    };
    if let Some(leave) = leave {
        remove_whole_lines(fix, leave.range());
        fix.insert_after(heredoc_end, format!("\n{}", leave.source()));
    }
    remove_whole_lines(fix, keyword);
    remove_whole_lines(fix, guard_branch(node, guard)?.range());
    Some(())
}

fn correct<'a>(
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    example: &str,
    is_multiline: bool,
    guard: Option<Guard>,
) -> Option<()> {
    let range = node.loc_keyword()?.join(node.condition()?.range());
    fix.replace(range, example);
    if node.is_then() {
        fix.replace(node.loc_begin()?, "\n");
    }
    let heredoc_end = heredoc_argument(guard_branch(node, guard))
        .and_then(|heredoc| heredoc.loc(LocKey::HeredocEnd));
    if is_multiline {
        let place = heredoc_end.filter(|_| guard.is_some()).unwrap_or(range);
        fix.insert_after(place, "\nend");
    }
    if let Some(heredoc_end) = heredoc_end {
        return correct_heredoc(fix, node, heredoc_end, guard);
    }
    fix.remove(node.loc_end()?);
    if let Some(keyword) = node.loc_else() {
        fix.remove(keyword);
        fix.remove(guard_branch(node, guard)?);
    }
    Some(())
}

fn register<'a>(cx: &Cx<'a>, node: Node<'a>, exit: &str, keyword: &str, guard: Option<Guard>) {
    let (Some(condition), Some(place)) = (node.condition(), node.loc_keyword()) else {
        return;
    };
    let condition = condition.source();
    let mut example = format!("{exit} {keyword} {condition}");
    let mut replacement = example.clone();
    let is_multiline = cx
        .max_line_length()
        .is_some_and(|max| node.column() + example.char_len() > max);
    if is_multiline {
        if is_trivial(node) {
            return;
        }
        example = format!("{keyword} {condition}; {exit}; end");
        replacement = format!("{keyword} {condition}\n  {exit}");
    }
    let message = format!(
        "Use a guard clause (`{example}`) instead of wrapping the code inside a conditional \
         expression."
    );
    cx.add(place, message, |fix| {
        let is_blocked = (node.has_else() && guard.is_none())
            || (heredoc_argument(guard_branch(node, guard)).is_some() && has_code_after_end(node))
            || (cx.keeps_code() && !is_multiline && uses_variable_before_condition(node, guard));
        if !is_blocked && correct(fix, node, &replacement, is_multiline, guard).is_none() {
            cx.abort();
        }
    });
}

fn is_after_conditional(node: Node<'_>) -> bool {
    let mut is_conditional = false;
    for sibling in node.parent().into_iter().flat_map(Node::child_nodes) {
        if sibling == node {
            break;
        }
        is_conditional = sibling.is(Kind::If);
    }
    is_conditional
}

fn has_min_body_length(cx: &Cx<'_>, node: Node<'_>) -> Option<bool> {
    let min = usize::try_from(cx.config.int("MinBodyLength").unwrap_or(1)).ok()?;
    let length = node.loc_end()?.line() - node.loc_keyword()?.line();
    (min > 0).then_some(length > min)
}

fn check_ending_body<'a>(cx: &Cx<'a>, body: Option<Node<'a>>) {
    let last = match body {
        Some(body) if body.is(Kind::Begin) => body.last_child().node(),
        body => body,
    };
    let Some(node) = last.filter(|last| last.is(Kind::If)) else {
        return;
    };
    if is_accepted_form(cx, node, true) {
        return;
    }
    match has_min_body_length(cx, node) {
        Some(true) => {}
        Some(false) => return,
        None => {
            cx.abort();
            return;
        }
    }
    if cx.config.truthy("AllowConsecutiveConditionals") && is_after_conditional(node) {
        return;
    }
    register(cx, node, "return", node.inverse_keyword(), None);
    check_ending_body(cx, node.if_branch());
}

fn check_if<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if is_accepted_form(cx, node, false) {
        return;
    }
    let (clause, keyword, guard) = if let Some(clause) = guard_clause(node.if_branch()) {
        (clause, node.keyword(), Guard::If)
    } else if let Some(clause) = guard_clause(node.else_branch()) {
        (clause, node.inverse_keyword(), Guard::Else)
    } else {
        return;
    };
    let operator = clause
        .parent()
        .filter(|parent| parent.kind().is_operator_keyword());
    match operator {
        Some(operator) => register(cx, node, operator.source(), keyword, None),
        None => register(cx, node, clause.source(), keyword, Some(guard)),
    }
}

impl<'a> Cop<'a> for GuardClause {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_definition = node.is_any_def()
            || (node.is_any_block()
                && node.is_method_in(&["define_method", "define_singleton_method"]));
        if node.is(Kind::If) {
            check_if(cx, node);
        } else if is_definition {
            check_ending_body(cx, node.body());
        }
    }
}

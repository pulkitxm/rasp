use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case],
    autocorrect: true,
    make: |_| Box::new(EmptyCaseCondition),
    ..CopDef::new("Style/EmptyCaseCondition")
};

struct EmptyCaseCondition;

const MSG: &str = "Do not use empty `case` condition, instead use an `if` expression.";

const NOT_SUPPORTED_PARENTS: &[Kind] = &[
    Kind::Return,
    Kind::Break,
    Kind::Next,
    Kind::Send,
    Kind::Csend,
    Kind::Yield,
    Kind::Super,
];

fn has_return(case: Node<'_>, whens: &[Node<'_>]) -> bool {
    whens
        .iter()
        .filter_map(|when| when.body())
        .chain(case.else_branch())
        .any(|body| body.each_node().any(|n| n.is(Kind::Return)))
}

fn keep_first_when_comments<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, range: Range<'a>) {
    let indent = spaces(range.column());
    let comments: String = cx
        .comments_in_lines(range.line(), range.last_line() - 1)
        .iter()
        .map(|comment| format!("{indent}{}\n", comment.text()))
        .collect();
    let line_beginning = range.with_begin(range.begin_pos() - range.column());
    fix.insert_before(line_beginning, comments);
}

fn parenthesize(condition: Node<'_>) -> String {
    let source = condition.source();
    if condition.is_assignment()
        || condition.is_any(&[Kind::If, Kind::And, Kind::Or])
        || condition.kind().is_range()
    {
        format!("({source})")
    } else {
        source.to_owned()
    }
}

fn is_tested<'a>(condition: Node<'a>, is_found: fn(Node<'a>) -> bool) -> bool {
    let is_logical = condition.is_any(&[Kind::Begin, Kind::And, Kind::Or])
        || (condition.is_call() && condition.is_negation_method());
    is_found(condition)
        || (is_logical
            && condition
                .child_nodes()
                .any(|part| is_tested(part, is_found)))
}

fn correct_conditions<'a>(fix: &mut Corrector<'a>, case: Node<'a>, when: Node<'a>) {
    let conditions = when.conditions();
    let (Some(first), Some(last)) = (conditions.first(), conditions.last()) else {
        return;
    };
    if case.parent().is_some()
        && when.is_then()
        && let Some(then) = when.loc_begin()
    {
        fix.replace(last.range().end().with_end(then.end_pos()), "\n");
    }
    if conditions.len() > 1 {
        let joined: Vec<_> = conditions.iter().map(|c| parenthesize(*c)).collect();
        fix.replace(first.range().join(last.range()), joined.join(" || "));
    }
}

impl<'a> Cop<'a> for EmptyCaseCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let whens = node.when_branches();
        if node.condition().is_some()
            || node
                .parent()
                .is_some_and(|p| p.is_any(NOT_SUPPORTED_PARENTS))
            || has_return(node, &whens)
        {
            return;
        }
        let keywords: Vec<_> = whens.iter().filter_map(|when| when.loc_keyword()).collect();
        let (Some(keyword), [first, rest @ ..]) = (node.loc_keyword(), keywords.as_slice()) else {
            return;
        };
        cx.add(keyword, MSG, |fix| {
            let is_range =
                |part: Node<'a>| part.is_any(&[Kind::Irange, Kind::Erange, Kind::Regexp]);
            let conditions = || whens.iter().flat_map(|when| when.conditions());
            if cx.keeps_code() && conditions().any(|condition| is_tested(condition, is_range)) {
                return;
            }
            let range = keyword.join(*first);
            fix.replace(range, "if");
            keep_first_when_comments(cx, fix, range);
            for when in rest {
                fix.replace(*when, "elsif");
            }
            for when in &whens {
                correct_conditions(fix, node, *when);
            }
        });
    }
}

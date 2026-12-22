use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::min_branches_count::has_min_branches_count;
use crate::kind::Kind;
use crate::regexp::captures;
use crate::source::RubyStr;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    incompatible: &["Style/IfInsideElse"],
    make: |_| Box::new(CaseLikeIf),
    ..CopDef::new("Style/CaseLikeIf")
};

struct CaseLikeIf;

fn is_const_reference(node: Node<'_>) -> bool {
    node.is(Kind::Const) && {
        let name = node.short_name();
        name.char_len() > 1 && name == name.to_uppercase()
    }
}

fn is_class_reference(node: Node<'_>) -> bool {
    node.is(Kind::Const) && node.short_name().chars().any(char::is_lowercase)
}

fn deparenthesize(node: Node<'_>) -> Option<Node<'_>> {
    let mut node = node;
    while node.is(Kind::Begin) {
        node = node.last_child().node()?;
    }
    Some(node)
}

fn is_value(node: Node<'_>) -> bool {
    node.is_literal() || is_const_reference(node)
}

fn target(node: Node<'_>) -> Option<Node<'_>> {
    let first = node.node(0);
    match node.kind() {
        Kind::Begin | Kind::Or => target(first?),
        Kind::MatchWithLvasgn => regexp_target(first?, node.node(1)?),
        Kind::Send => match node.method_name() {
            "is_a?" => first,
            "==" | "eql?" | "equal?" => {
                let (receiver, argument) = (first?, node.first_argument()?);
                if is_value(argument) {
                    Some(receiver)
                } else {
                    is_value(receiver).then_some(argument)
                }
            }
            "===" => node.first_argument(),
            "include?" | "cover?" => {
                let is_range = deparenthesize(first?)?.kind().is_range();
                node.first_argument().filter(|_| is_range)
            }
            "match" | "match?" | "=~" => regexp_target(first?, node.first_argument()?),
            _ => None,
        },
        _ => None,
    }
}

fn regexp_target<'a>(receiver: Node<'a>, argument: Node<'a>) -> Option<Node<'a>> {
    if receiver.is(Kind::Regexp) {
        Some(argument)
    } else {
        argument.is(Kind::Regexp).then_some(receiver)
    }
}

fn operand_beside<'a>(lhs: Node<'a>, rhs: Node<'a>, target: Node<'a>) -> Option<Node<'a>> {
    let (lhs, rhs) = (deparenthesize(lhs)?, deparenthesize(rhs)?);
    if lhs == target {
        Some(rhs)
    } else {
        (rhs == target).then_some(lhs)
    }
}

fn condition<'a>(node: Node<'a>, target: Node<'a>) -> Option<Node<'a>> {
    let receiver = node.node(0)?;
    if node.is(Kind::MatchWithLvasgn) {
        return operand_beside(receiver, node.node(1)?, target);
    }
    let argument = node.first_argument().filter(|_| node.is(Kind::Send))?;
    match node.method_name() {
        "is_a?" => (receiver == target).then_some(argument),
        "==" | "eql?" | "equal?" => {
            operand_beside(receiver, argument, target).filter(|found| !is_class_reference(*found))
        }
        "=~" | "match" | "match?" => operand_beside(receiver, argument, target),
        "===" => (argument == target).then_some(receiver),
        "include?" | "cover?" => {
            deparenthesize(receiver).filter(|r| r.kind().is_range() && argument == target)
        }
        _ => None,
    }
}

fn collect_conditions<'a>(node: Node<'a>, target: Node<'a>) -> Option<Vec<Node<'a>>> {
    match node.kind() {
        Kind::Begin => collect_conditions(node.node(0)?, target),
        Kind::Or => {
            let mut conditions = collect_conditions(node.node(0)?, target)?;
            conditions.extend(collect_conditions(node.node(1)?, target)?);
            Some(conditions)
        }
        _ => Some(vec![condition(node, target)?]),
    }
}

fn has_named_captures(node: Node<'_>) -> bool {
    if !node.is(Kind::Regexp) {
        return false;
    }
    let parts = node.child_nodes().filter(|part| !part.is(Kind::Regopt));
    let source: String = parts
        .map(|part| {
            if part.is(Kind::Begin) {
                spaces(part.source().char_len())
            } else {
                part.source().to_owned()
            }
        })
        .collect();
    captures(&source, node.has_regexp_option("x")).named > 0
}

fn uses_captures(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::MatchWithLvasgn => {
            node.loc_selector().is_some_and(|s| s.is("=~"))
                && node.node(0).is_some_and(has_named_captures)
        }
        Kind::Send if node.is_method("match") => {
            let sides = [node.receiver(), node.first_argument()];
            sides
                .into_iter()
                .any(|side| side.is_none_or(has_named_captures))
        }
        _ => false,
    }
}

fn is_candidate(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.is_if()
        && !node.is_modifier_form()
        && node.is_elsif_conditional()
        && has_min_branches_count(cx, node)
}

fn branches_with_conditions<'a>(
    node: Node<'a>,
    target: Node<'a>,
) -> Option<Vec<(Node<'a>, Vec<Node<'a>>)>> {
    std::iter::successors(Some(node), |node| {
        node.else_branch().filter(|branch| branch.is_elsif())
    })
    .map(|branch| {
        let condition = branch.condition().filter(|c| !uses_captures(*c))?;
        Some((branch, collect_conditions(condition, target)?))
    })
    .collect()
}

impl<'a> Cop<'a> for CaseLikeIf {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_candidate(cx, node) {
            return;
        }
        let Some(target) = node.condition().and_then(target) else {
            return;
        };
        let Some(branches) = branches_with_conditions(node, target) else {
            return;
        };
        cx.add(node, "Convert `if-elsif` to `case-when`.", |fix| {
            let indent = spaces(node.column());
            fix.insert_before(node, format!("case {}\n{indent}", target.source()));
            for (branch, conditions) in branches {
                let (Some(keyword), Some(condition)) = (branch.loc_keyword(), branch.condition())
                else {
                    continue;
                };
                let sources: Vec<_> = conditions.iter().map(|c| c.source()).collect();
                fix.replace(
                    cx.range(keyword.begin_pos(), condition.end_pos()),
                    format!("when {}", sources.join(", ")),
                );
            }
        });
    }
}

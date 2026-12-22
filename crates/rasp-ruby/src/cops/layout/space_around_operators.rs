use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::preceding_following_alignment::{
    AdjacentAlignment, Direction, EqualsAlignment,
};
use crate::kind::Kind;
use crate::source::{Range, RubyStr, is_space};
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Defs,
        Kind::Send,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Sclass,
        Kind::Pair,
        Kind::Masgn,
        Kind::OrAsgn,
        Kind::AndAsgn,
        Kind::Or,
        Kind::And,
        Kind::MatchAlt,
        Kind::MatchAs,
        Kind::Resbody,
        Kind::MatchPattern,
        Kind::Casgn,
        Kind::Class,
        Kind::Def,
        Kind::OpAsgn,
        Kind::If,
    ],
    autocorrect: true,
    incompatible: &["Style/SelfAssignment"],
    make: |_| Box::<SpaceAroundOperators>::default(),
    ..CopDef::new("Layout/SpaceAroundOperators")
};

#[derive(Default)]
struct SpaceAroundOperators {
    alignment: AdjacentAlignment,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Usage {
    Assignment,
    SpecialAssignment,
    Pair,
    Other,
}

fn is_rational_literal(node: Node<'_>) -> bool {
    node.is_method("/")
        && node.receiver().is_some_and(|r| r.is(Kind::Int))
        && node.first_argument().is_some_and(|a| a.is(Kind::Rational))
}

fn is_regular_operator(node: Node<'_>) -> bool {
    node.is_binary_operation()
        && !node.is_dot()
        && !node.is_double_colon()
        && !node.is_method_in(&["[]", "!", "[]="])
}

fn is_equal_sign_alignment_forced(cx: &Cx<'_>) -> bool {
    cx.all
        .for_cop("Layout/ExtraSpacing")
        .truthy("ForceEqualSignAlignment")
}

fn is_hash_table_style(cx: &Cx<'_>) -> bool {
    cx.all
        .for_cop("Layout/HashAlignment")
        .strings("EnforcedHashRocketStyle")
        .iter()
        .any(|style| style == "table")
}

fn is_tight(cx: &Cx<'_>, operator: &str, right: Node<'_>) -> bool {
    let is_spaced = |key| cx.config.str(key) == Some("space");
    match operator {
        "**" => !is_spaced("EnforcedStyleForExponentOperator"),
        "/" => right.is(Kind::Rational) && !is_spaced("EnforcedStyleForRationalLiterals"),
        _ => false,
    }
}

fn is_space_missing(with_space: Range<'_>) -> bool {
    let text = with_space.source();
    let is_continued = || {
        let end = with_space.end_pos();
        with_space.src.slice(end, end + 2) == "\\\n"
    };
    !text.starts_with(is_space) || !(text.ends_with(is_space) || is_continued())
}

fn is_rocket_repeated(pair: Node<'_>, operator: Range<'_>) -> bool {
    let pairs = pair.parent().map(Node::pairs).unwrap_or_default();
    pairs
        .into_iter()
        .filter(|pair| pair.is_hash_rocket())
        .filter_map(Node::loc_operator)
        .filter(|other| other.column() == operator.column())
        .nth(1)
        .is_some()
}

fn operand<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<(Usage, Option<Range<'a>>, Node<'a>)> {
    let operator = node.loc_operator();
    Some(match node.kind() {
        Kind::Pair => {
            let is_table =
                is_hash_table_style(cx) && !node.parent().is_some_and(Node::is_pairs_on_same_line);
            if !node.is_hash_rocket() || is_table {
                return None;
            }
            (Usage::Pair, operator, node)
        }
        Kind::Send if is_rational_literal(node) => return None,
        Kind::Send if node.is_setter_method() => {
            (Usage::SpecialAssignment, operator, node.first_argument()?)
        }
        Kind::Send if is_regular_operator(node) => {
            (Usage::Other, node.loc_selector(), node.first_argument()?)
        }
        Kind::Send => return None,
        Kind::OpAsgn | Kind::OrAsgn | Kind::AndAsgn => {
            let usage = if node.is(Kind::OpAsgn) {
                Usage::SpecialAssignment
            } else {
                Usage::Assignment
            };
            (usage, operator, node.rhs()?)
        }
        Kind::Class => (Usage::Other, operator, node.node(1)?),
        Kind::Def | Kind::Defs => (
            Usage::Assignment,
            node.loc(LocKey::Assignment),
            node.body().filter(|_| node.is_endless())?,
        ),
        Kind::MatchPattern if cx.ruby < 30 => return None,
        Kind::Sclass | Kind::MatchPattern | Kind::MatchAlt | Kind::MatchAs => {
            (Usage::Other, operator, node)
        }
        Kind::Resbody => (Usage::Other, node.loc(LocKey::Assoc), node.node(1)?),
        Kind::And | Kind::Or => (Usage::Other, operator, node.rhs()?),
        _ => (Usage::Assignment, operator, node.rhs()?),
    })
}

impl SpaceAroundOperators {
    fn has_excess_leading_space<'a>(
        &self,
        cx: &Cx<'a>,
        usage: Usage,
        operator: Range<'a>,
        with_space: Range<'a>,
        right: Node<'a>,
    ) -> bool {
        if !cx.config.truthy("AllowForAlignment") || !with_space.source().starts_with("  ") {
            return false;
        }
        let is_grouped = usage == Usage::Assignment
            || (usage == Usage::SpecialAssignment && is_equal_sign_alignment_forced(cx));
        if !is_grouped {
            return !self.alignment.is_aligned_with_operator(cx, operator)
                && !(usage == Usage::Pair && is_rocket_repeated(right, operator));
        }
        let alignment = |direction| self.alignment.equals_alignment(cx, operator, direction);
        alignment(Direction::Preceding) != EqualsAlignment::Aligned
            && alignment(Direction::Subsequent) == EqualsAlignment::Unaligned
    }

    fn check<'a>(&self, cx: &Cx<'a>, usage: Usage, operator: Range<'a>, right: Node<'a>) {
        let with_space = with_surrounding_space(operator, Space::BOTH);
        let is_before_comment = cx
            .comment_at_line(operator.line())
            .is_some_and(|comment| comment.range.column() == with_space.last_column());
        let (text, name) = (with_space.source(), operator.source());
        if text.starts_with('\n') || is_before_comment {
            return;
        }
        let message = if is_tight(cx, name, right) {
            if with_space == operator {
                return;
            }
            format!("Space around operator `{name}` detected.")
        } else if is_space_missing(with_space) {
            format!("Surrounding space missing for operator `{name}`.")
        } else if self.has_excess_leading_space(cx, usage, operator, with_space, right)
            || (text.ends_with("  ")
                && !(cx.config.truthy("AllowForAlignment")
                    && self.alignment.is_aligned_with_something(cx, right.range())))
        {
            format!("Operator `{name}` should be surrounded by a single space.")
        } else {
            return;
        };
        cx.add(operator, message, |fix| {
            let name = text.strip_ws();
            if is_tight(cx, name, right) {
                fix.replace(with_space, name);
            } else if text.ends_with('\n') {
                fix.replace(with_space, format!(" {name}\n"));
            } else if is_equal_sign_alignment_forced(cx) && !text.ends_with(' ') {
                fix.insert_after(with_space, " ");
            } else {
                fix.replace(with_space, format!(" {name} "));
            }
        });
    }
}

impl<'a> Cop<'a> for SpaceAroundOperators {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::If) {
            for (key, branch) in [
                (LocKey::Question, node.if_branch()),
                (LocKey::Colon, node.else_branch()),
            ] {
                if let (true, Some(operator), Some(branch)) =
                    (node.is_ternary(), node.loc(key), branch)
                {
                    self.check(cx, Usage::Other, operator, branch);
                }
            }
        } else if let Some((usage, Some(operator), right)) = operand(node, cx) {
            self.check(cx, usage, operator, right);
        }
    }
}

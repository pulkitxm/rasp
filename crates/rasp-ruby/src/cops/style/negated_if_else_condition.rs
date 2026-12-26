use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::branch_swap::can_swap;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::{Space, by_whole_lines, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    incompatible: &["Style/InverseMethods", "Style/Not"],
    make: |_| Box::new(NegatedIfElseCondition::default()),
    ..CopDef::new("Style/NegatedIfElseCondition")
};

#[derive(Default)]
struct NegatedIfElseCondition<'a> {
    corrected: Vec<Node<'a>>,
}

fn is_if_else(node: Node<'_>) -> bool {
    !node.is_elsif() && node.else_branch().is_some_and(|branch| !branch.is_elsif())
}

fn negated_condition<'a>(node: Node<'a>) -> Option<Node<'a>> {
    let mut condition = node.condition()?;
    while condition.is_any(&[Kind::Begin, Kind::Kwbegin]) {
        condition = condition.node(0)?;
    }
    let is_double_negation = condition.is_negation_method()
        && condition.receiver().is_some_and(|inner| {
            inner.is(Kind::Send) && inner.is_method("!") && !inner.has_arguments()
        });
    (condition.is(Kind::Send)
        && !is_double_negation
        && (condition.is_negation_method() || condition.is_method_in(&["!=", "!~"]))
        && condition.arguments().len() < 2)
        .then_some(condition)
}

fn inverted_source(condition: Node<'_>) -> Option<String> {
    let receiver = condition.receiver()?.source();
    if condition.is_negation_method() {
        return Some(receiver.to_owned());
    }
    let operator = condition.method_name().replacen('!', "=", 1);
    let argument = condition.first_argument()?.source();
    Some(format!("{receiver} {operator} {argument}"))
}

fn else_removal_range(keyword: Range<'_>) -> Range<'_> {
    let line = keyword.source_line();
    if line.strip_ws() == "else" {
        return by_whole_lines(keyword, true);
    }
    let space = if keyword.last_column() == line.rstrip().char_len() {
        Space::BOTH
    } else {
        Space::RIGHT
    };
    with_surrounding_space(keyword, space.no_newlines())
}

fn branch_ranges<'a>(node: Node<'a>) -> Option<(Range<'a>, Range<'a>)> {
    if node.is_ternary() {
        return Some((node.if_branch()?.range(), node.else_branch()?.range()));
    }
    let start = node.loc_begin().or_else(|| node.condition()?.expr())?;
    let (keyword, end) = (node.loc_else()?, node.loc_end()?);
    let src = start.src;
    Some((
        src.range(start.end_pos(), keyword.begin_pos()),
        src.range(keyword.end_pos(), end.begin_pos()),
    ))
}

fn swap_branches<'a>(fix: &mut Corrector<'a>, node: Node<'a>) -> Option<()> {
    if node.if_branch().is_none() {
        fix.remove(else_removal_range(node.loc_else()?));
    } else {
        let (if_range, else_range) = branch_ranges(node)?;
        fix.swap(if_range, else_range);
    }
    Some(())
}

impl<'a> Cop<'a> for NegatedIfElseCondition<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_if_else(node) {
            return;
        }
        let Some(condition) = negated_condition(node) else {
            return;
        };
        let kind = if node.is_ternary() {
            "ternary"
        } else {
            "if-else"
        };
        let message = format!("Invert the negated condition and swap the {kind} branches.");
        cx.add(node, message, |fix| {
            if node
                .ancestors()
                .any(|ancestor| self.corrected.iter().any(|node| node.same(ancestor)))
            {
                return;
            }
            let is_swap = node.if_branch().is_some();
            let is_safe = |(first, second)| can_swap(node, first, second);
            if cx.keeps_code() && is_swap && !branch_ranges(node).is_some_and(is_safe) {
                return;
            }
            let Some(replacement) = inverted_source(condition) else {
                cx.abort();
                return;
            };
            fix.replace(condition, replacement);
            if swap_branches(fix, node).is_none() {
                cx.abort();
                return;
            }
            self.corrected.push(node);
        });
    }
}

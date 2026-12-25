use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::select_by::{Filter, unwrap_parentheses};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["select", "filter", "find_all", "reject", "find", "detect"],
    autocorrect: true,
    make: |_| Box::new(SelectByRange),
    ..CopDef::new("Style/SelectByRange")
};

struct SelectByRange;

fn is_range_operand(node: Node<'_>) -> bool {
    !node.is_assignment()
        && !node.is_any(&[
            Kind::If,
            Kind::Irange,
            Kind::Erange,
            Kind::Splat,
            Kind::Defined,
        ])
}

fn range(filter: &Filter<'_>) -> Option<(String, bool)> {
    let check = unwrap_parentheses(filter.check);
    if !check.is(Kind::Send) {
        return None;
    }
    let receiver = check.receiver()?;
    let first = check.first_argument()?;
    if check.is_method("between?") && check.child_count() == 4 && filter.is_variable(receiver) {
        let last = check.last_argument()?;
        let is_safe = [first, last]
            .iter()
            .all(|&end| is_range_operand(end) && !filter.is_using_variable(end));
        return Some((format!("{}..{}", first.source(), last.source()), is_safe));
    }
    let range = unwrap_parentheses(receiver);
    (check.is_method_in(&["cover?", "include?"])
        && check.child_count() == 3
        && range.kind().is_range()
        && filter.is_variable(first))
    .then(|| (range.source().to_owned(), !filter.is_using_variable(range)))
}

impl<'a> Cop<'a> for SelectByRange {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(filter) = Filter::of(node) else {
            return;
        };
        let Some((range, is_safe)) = range(&filter) else {
            return;
        };
        let method = filter.grep();
        let is_find = node.is_method_in(&["find", "detect"]);
        let (shown, suffix) = if is_find {
            ("(...).first", ".first")
        } else {
            ("", "")
        };
        let message = format!(
            "Prefer `{method}{shown}` to `{}` with a range check.",
            node.method_name()
        );
        cx.add(filter.block, message, |fix| {
            if is_safe && !(is_find && node.has_arguments()) {
                filter.replace(fix, &format!("{method}({range}){suffix}"));
            }
        });
    }
}

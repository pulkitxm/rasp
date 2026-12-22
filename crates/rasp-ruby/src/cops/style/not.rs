use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["!"],
    autocorrect: true,
    make: |_| Box::new(Not),
    ..CopDef::new("Style/Not")
};

struct Not;

const OPPOSITE_METHODS: &[(&str, &str)] = &[
    ("==", "!="),
    ("!=", "=="),
    ("<=", ">"),
    (">", "<="),
    ("<", ">="),
    (">=", "<"),
];

fn opposite_method(node: Node<'_>) -> Option<(Range<'_>, &'static str)> {
    let (_, opposite) = OPPOSITE_METHODS
        .iter()
        .find(|(name, _)| node.is(Kind::Send) && node.is_method(name))?;
    Some((node.loc_selector()?, opposite))
}

fn needs_parentheses(node: Node<'_>) -> bool {
    node.kind().is_operator_keyword()
        || (node.is(Kind::Send)
            && (node.is_binary_operation() || (node.is_unary_operation() && node.is_method("~"))))
        || node.is_ternary()
        || node.kind().is_range()
        || node.is_any(&[Kind::Iflipflop, Kind::Eflipflop])
        || node.is_assignment()
}

impl<'a> Cop<'a> for Not {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((receiver, selector)) = node
            .receiver()
            .zip(node.loc_selector())
            .filter(|_| node.is_prefix_not())
        else {
            return;
        };
        cx.add(selector, "Use `!` instead of `not`.", |fix| {
            let range = with_surrounding_space(selector, Space::RIGHT);
            if let Some((operator, opposite)) = opposite_method(receiver) {
                fix.remove(range);
                fix.replace(operator, opposite);
            } else if needs_parentheses(receiver) {
                fix.replace(range, "!(");
                fix.insert_after(node, ")");
            } else {
                fix.replace(range, "!");
            }
        });
    }
}

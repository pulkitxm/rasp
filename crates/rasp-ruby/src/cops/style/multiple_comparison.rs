use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Or],
    autocorrect: true,
    make: |cx| {
        Box::new(MultipleComparison {
            allow_methods: cx
                .config
                .get("AllowMethodComparison")
                .is_none_or(|value| value.truthy()),
            threshold: cx
                .config
                .int("ComparisonsThreshold")
                .map_or(2, |threshold| usize::try_from(threshold).unwrap_or(0)),
        })
    },
    ..CopDef::new("Style/MultipleComparison")
};

struct MultipleComparison {
    allow_methods: bool,
    threshold: usize,
}

const CHANGING_READERS: &[&str] = &[
    "<<",
    "ask",
    "delete",
    "delete_at",
    "delete_if",
    "deq",
    "dequeue",
    "getbyte",
    "getc",
    "getch",
    "gets",
    "next",
    "next_token",
    "pop",
    "prompt",
    "rand",
    "read",
    "read_nonblock",
    "readbyte",
    "readchar",
    "readline",
    "readpartial",
    "receive",
    "recv",
    "resume",
    "scan",
    "scan_until",
    "shift",
    "sysread",
    "take",
    "unshift",
];

pub(crate) fn changes_on_every_call(variable: Node<'_>) -> bool {
    variable.each_node().any(|part| {
        part.is_any_block()
            || (part.is_call()
                && (part.is_method_in(CHANGING_READERS) || part.method_name().ends_with('!')))
    })
}

#[derive(Default)]
struct Comparisons<'a> {
    variable: Option<Node<'a>>,
    has_others: bool,
    values: Vec<Node<'a>>,
    skipped: Vec<Node<'a>>,
}

impl MultipleComparison {
    fn comparison<'a>(&self, node: Node<'a>) -> Option<(Node<'a>, Node<'a>)> {
        let is_variable = |side: &Node<'_>| side.is(Kind::Lvar) || side.is_call();
        let (left, right) = (node.receiver()?, node.node(2)?);
        if !node.is(Kind::Send) || !node.is_method("==") || node.child_count() != 3 {
            return None;
        }
        let (variable, value) = if is_variable(&left) {
            (left, right)
        } else if is_variable(&right) {
            (right, left)
        } else {
            return None;
        };
        (self.allow_methods || !variable.is_call()).then_some((variable, value))
    }

    fn is_nested_comparison(&self, node: Node<'_>) -> bool {
        node.is(Kind::Or)
            && node
                .child_nodes()
                .all(|side| self.comparison(side).is_some() || self.is_nested_comparison(side))
    }

    fn collect<'a>(&self, node: Node<'a>, found: &mut Comparisons<'a>) {
        if node.is(Kind::Or) {
            for side in node.child_nodes() {
                self.collect(side, found);
            }
            return;
        }
        let Some((variable, value)) = self.comparison(node) else {
            return;
        };
        if variable.is(Kind::Lvar) && value.is(Kind::Lvar) {
            return;
        }
        if self.allow_methods && value.is_call() {
            found.skipped.push(node);
            return;
        }
        found.has_others |= *found.variable.get_or_insert(variable) != variable;
        if !found.has_others {
            found.values.push(value);
        }
    }
}

impl<'a> Cop<'a> for MultipleComparison {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.parent().is_some_and(|parent| parent.is(Kind::Or))
            || !self.is_nested_comparison(node)
        {
            return;
        }
        let mut found = Comparisons::default();
        self.collect(node, &mut found);
        let comparison = |value: Option<&Node<'a>>| value.and_then(|value| value.parent());
        let (Some(variable), Some(first), Some(last)) = (
            found.variable,
            comparison(found.values.first()),
            comparison(found.values.last()),
        ) else {
            return;
        };
        let range = first.range().join(last.range());
        if found.values.len() < self.threshold
            || found
                .skipped
                .iter()
                .any(|skipped| range.contains(skipped.range()))
        {
            return;
        }
        let message = "Avoid comparing a variable with multiple items in a conditional, use `Array#include?` instead.";
        let values: Vec<_> = found.values.iter().map(|value| value.source()).collect();
        cx.add(range, message, |fix| {
            if !cx.keeps_code() || !changes_on_every_call(variable) {
                let list = values.join(", ");
                fix.replace(range, format!("[{list}].include?({})", variable.source()));
            }
        });
    }
}

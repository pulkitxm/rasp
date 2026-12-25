use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["+", "-", "succ", "pred", "next"],
    autocorrect: true,
    make: |_| Box::new(RandomWithOffset),
    ..CopDef::new("Style/RandomWithOffset")
};

struct RandomWithOffset;

struct Rand<'a> {
    receiver: Option<Node<'a>>,
    first: i128,
    last: i128,
}

fn integer(node: Option<Node<'_>>) -> Option<i128> {
    node.filter(|n| n.is(Kind::Int))?.child(0).int()
}

fn rand(node: Node<'_>) -> Option<Rand<'_>> {
    let receiver = node.receiver();
    let is_rand = node.is(Kind::Send)
        && node.child_count() == 3
        && node.is_method("rand")
        && receiver.is_none_or(|r| r.is_global_const("Random") || r.is_global_const("Kernel"));
    let limit = node.first_argument().filter(|_| is_rand)?;
    let (first, last) = if limit.kind().is_range() {
        let last = integer(limit.node(1))?;
        let excluded = i128::from(limit.is(Kind::Erange));
        (integer(limit.node(0))?, last.checked_sub(excluded)?)
    } else {
        (0, integer(Some(limit))?.checked_sub(1)?)
    };
    Some(Rand {
        receiver,
        first,
        last,
    })
}

fn shifted(node: Node<'_>) -> Option<(Option<Node<'_>>, i128, i128)> {
    let receiver = node.receiver()?;
    let argument = node.first_argument();
    if let Some(offset) = integer(Some(receiver)) {
        let Rand {
            receiver,
            first,
            last,
        } = rand(argument.filter(|_| node.child_count() == 3)?)?;
        let (first, last) = match node.method_name() {
            "+" => (offset.checked_add(first)?, offset.checked_add(last)?),
            "-" => (offset.checked_sub(last)?, offset.checked_sub(first)?),
            _ => return None,
        };
        return Some((receiver, first, last));
    }
    let offset = match (node.method_name(), node.child_count()) {
        ("+", 3) => integer(argument)?,
        ("-", 3) => integer(argument)?.checked_neg()?,
        ("succ" | "next", 2) => 1,
        ("pred", 2) => -1,
        _ => return None,
    };
    let Rand {
        receiver,
        first,
        last,
    } = rand(receiver)?;
    Some((
        receiver,
        first.checked_add(offset)?,
        last.checked_add(offset)?,
    ))
}

impl<'a> Cop<'a> for RandomWithOffset {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((receiver, first, last)) = shifted(node) else {
            return;
        };
        cx.add(
            node,
            "Prefer ranges when generating random numbers instead of integers with offsets.",
            |fix| {
                let prefix = receiver.map_or_else(String::new, |r| format!("{}.", r.source()));
                fix.replace(node, format!("{prefix}rand({first}..{last})"));
            },
        );
    }
}

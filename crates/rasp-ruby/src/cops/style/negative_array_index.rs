use crate::ast::Child;
use crate::ast::Node;
use crate::ast::int_text;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["[]"],
    autocorrect: true,
    make: |_| Box::new(NegativeArrayIndex),
    ..CopDef::new("Style/NegativeArrayIndex")
};

struct NegativeArrayIndex;

fn length_subtraction<'a>(node: Node<'a>) -> Option<(Option<Node<'a>>, String)> {
    let length = node.receiver().filter(|length| {
        length.is(Kind::Send)
            && length.child_count() == 2
            && length.is_method_in(&["length", "size", "count"])
    })?;
    let (Kind::Send, "-", 3) = (node.kind(), node.method_name(), node.child_count()) else {
        return None;
    };
    let Child::Int(number) = node.node(2).filter(|index| index.is(Kind::Int))?.child(0) else {
        return None;
    };
    let index = int_text(number);
    (index != "0" && !index.starts_with('-')).then_some((length.receiver(), index))
}

fn is_preserving(node: Node<'_>) -> bool {
    node.receiver().is_none_or(|receiver| {
        node.is_method_in(&["sort", "reverse", "shuffle", "rotate"]) && is_preserving(receiver)
    })
}

fn base_receiver(node: Node<'_>) -> Option<Node<'_>> {
    let receiver = node.receiver()?;
    if receiver.receiver().is_none() {
        Some(receiver)
    } else {
        base_receiver(receiver)
    }
}

fn is_same_receiver(length_receiver: Option<Node<'_>>, array: Node<'_>) -> bool {
    let Some(length_receiver) = length_receiver else {
        return array.is(Kind::Self_);
    };
    if !is_preserving(array) || !is_preserving(length_receiver) {
        return false;
    }
    length_receiver.source() == array.source()
        || base_receiver(array).is_some_and(|base| {
            base.source()
                == base_receiver(length_receiver)
                    .unwrap_or(length_receiver)
                    .source()
        })
}

struct RangeIndex<'a> {
    start: Node<'a>,
    operator: &'static str,
    end: Node<'a>,
    index: String,
    current_end: &'a str,
}

fn range_index<'a>(argument: Node<'a>, array: Node<'a>) -> Option<RangeIndex<'a>> {
    let range = if argument.is(Kind::Begin) {
        argument.node(0)?
    } else {
        argument
    };
    if !range.kind().is_range() {
        return None;
    }
    let (start, end) = (range.node(0)?, range.node(1)?);
    if !is_preserving(start) {
        return None;
    }
    let inner = if end.child_count() == 1 {
        end.node(0)?
    } else {
        end
    };
    let (length_receiver, index) = length_subtraction(inner)?;
    (is_preserving(array) && length_receiver?.source() == array.source()).then(|| RangeIndex {
        start,
        operator: if range.is(Kind::Erange) { "..." } else { ".." },
        end,
        index,
        current_end: if end.is(Kind::Begin) {
            end.source()
        } else {
            inner.source()
        },
    })
}

fn check_range<'a>(cx: &Cx<'a>, argument: Node<'a>, array: Node<'a>, range: &RangeIndex<'a>) {
    let RangeIndex {
        operator, index, ..
    } = range;
    let start = range.start.source();
    let (open, close) = if argument.is(Kind::Begin) {
        ("(", ")")
    } else {
        ("", "")
    };
    let array = array.source();
    let replacement = format!("{open}{start}{operator}-{index}{close}");
    let message = format!(
        "Use `{array}[{replacement}]` instead of `{array}[{open}{start}{operator}{}{close}]`.",
        range.current_end
    );
    cx.add(range.end, message, |fix| fix.replace(argument, replacement));
}

impl<'a> Cop<'a> for NegativeArrayIndex {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(argument), Some(array)) = (node.first_argument(), node.receiver()) else {
            return;
        };
        if let Some(range) = range_index(argument, array) {
            check_range(cx, argument, array, &range);
            return;
        }
        let Some((_, index)) = length_subtraction(argument)
            .filter(|(length_receiver, _)| is_same_receiver(*length_receiver, array))
        else {
            return;
        };
        let array = array.source();
        let message = format!(
            "Use `{array}[-{index}]` instead of `{array}[{}]`.",
            argument.source()
        );
        cx.add(argument, message, |fix| {
            fix.replace(argument, format!("-{index}"));
        });
    }
}

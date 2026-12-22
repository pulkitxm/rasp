use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["first", "last", "[]", "at", "slice"],
    autocorrect: true,
    make: |_| Box::new(Sample),
    ..CopDef::new("Style/Sample")
};

struct Sample;

fn int(node: Node<'_>) -> Option<i128> {
    node.child(0).int().filter(|_| node.is(Kind::Int))
}

fn sample_size(arguments: &[Node<'_>]) -> Option<Option<i128>> {
    match *arguments {
        [range] if range.kind().is_range() => {
            let is_from_start = range.node(0).is_none_or(|low| int(low) == Some(0));
            let high = range.node(1).and_then(int).filter(|&high| high >= 0)?;
            let size = high + i128::from(range.is(Kind::Irange));
            is_from_start.then_some(Some(size))
        }
        [index] => int(index)
            .filter(|index| [0, -1].contains(index))
            .map(|_| None),
        [start, length] => {
            let length = int(length)?;
            (int(start) == Some(0)).then_some(Some(length))
        }
        _ => Some(None),
    }
}

fn sample_argument(node: Node<'_>) -> Option<Option<String>> {
    let arguments = node.arguments();
    if node.is_method_in(&["first", "last"]) {
        return Some(arguments.first().map(|count| count.source().to_owned()));
    }
    let size = sample_size(&arguments)?;
    Some(
        size.filter(|_| !node.is_method("at"))
            .map(|size| size.to_string()),
    )
}

impl<'a> Cop<'a> for Sample {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(shuffle) = node
            .receiver()
            .filter(|receiver| receiver.is_call() && receiver.is_method("shuffle"))
        else {
            return;
        };
        let (Some(size), Some(selector)) = (sample_argument(node), shuffle.loc_selector()) else {
            return;
        };
        let random = shuffle.first_argument();
        let arguments: Vec<_> = size
            .into_iter()
            .chain(random.map(|random| random.source().to_owned()))
            .collect();
        let correct = if arguments.is_empty() {
            "sample".to_owned()
        } else {
            format!("sample({})", arguments.join(", "))
        };
        let range = selector.with_end(node.end_pos());
        let message = format!("Use `{correct}` instead of `{}`.", range.source());
        if random.is_none() {
            cx.add(range, message, |fix| fix.replace(range, &correct));
        } else {
            cx.offense(range, message);
        }
    }
}

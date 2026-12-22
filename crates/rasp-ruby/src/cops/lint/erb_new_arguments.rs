use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new"],
    min_ruby: 26,
    autocorrect: true,
    make: |_| Box::new(ErbNewArguments),
    ..CopDef::new("Lint/ErbNewArguments")
};

struct ErbNewArguments;

fn message(index: usize, value: &str) -> String {
    let (name, position) = match index {
        1 => {
            return "Passing safe_level with the 2nd argument of `ERB.new` is deprecated. Do not \
                    use it, and specify other arguments as keyword arguments."
                .to_owned();
        }
        2 => ("trim_mode", "3rd"),
        _ => ("eoutvar", "4th"),
    };
    format!(
        "Passing {name} with the {position} argument of `ERB.new` is deprecated. Use keyword \
         argument like `ERB.new(str, {name}: {value})` instead."
    )
}

fn keyword_argument(name: &str, position: usize, arguments: &[Node<'_>]) -> Option<String> {
    let positional = arguments
        .get(position)
        .copied()
        .filter(|argument| !argument.is(Kind::Hash));
    let value = positional.or_else(|| {
        let options = arguments.last().filter(|last| last.is(Kind::Hash))?;
        options
            .pairs()
            .into_iter()
            .rfind(|pair| pair.key().is_some_and(|key| key.source() == name))?
            .value()
    })?;
    Some(format!("{name}: {}", value.source()))
}

impl<'a> Cop<'a> for ErbNewArguments {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.receiver().is_some_and(|r| r.is_global_const("ERB")) {
            return;
        }
        let arguments = node.arguments();
        let (Some(first), Some(last)) = (arguments.first(), arguments.last()) else {
            return;
        };
        for (index, argument) in arguments.iter().enumerate().take(4).skip(1) {
            if argument.is(Kind::Hash) {
                continue;
            }
            cx.add(*argument, message(index, argument.source()), |fix| {
                let good: Vec<_> = [
                    Some(first.source().to_owned()),
                    keyword_argument("trim_mode", 2, &arguments),
                    keyword_argument("eoutvar", 3, &arguments),
                ]
                .into_iter()
                .flatten()
                .collect();
                fix.replace(first.range().join(last.range()), good.join(", "));
            });
        }
    }
}

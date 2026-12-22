use crate::ast::LocKey;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new", "digest"],
    autocorrect: true,
    make: |_| Box::new(DeprecatedOpenSSLConstant),
    ..CopDef::new("Lint/DeprecatedOpenSSLConstant")
};

const NO_ARG_ALGORITHMS: &[&str] = &["BF", "DES", "IDEA", "RC4"];

struct DeprecatedOpenSSLConstant;

fn algorithm_constant(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let algorithm = node.receiver().filter(|r| r.is(Kind::Const))?;
    let class = algorithm.namespace().filter(|n| {
        n.is(Kind::Const)
            && matches!(n.short_name(), "Cipher" | "Digest")
            && n.namespace()
                .is_some_and(|space| space.is_global_const("OpenSSL"))
    })?;
    (algorithm.short_name() != "Digest").then_some((algorithm, class))
}

fn parts(text: &str) -> Vec<String> {
    let mut parts: Vec<_> = text.split('-').map(str::to_lowercase).collect();
    while parts.last().is_some_and(String::is_empty) {
        parts.pop();
    }
    parts
}

fn cipher_arguments(name: &str, arguments: &[Node<'_>]) -> Option<String> {
    let name = if NO_ARG_ALGORITHMS.contains(&name) {
        name.to_owned()
    } else {
        let chars: Vec<char> = name.chars().collect();
        let chunks: Vec<String> = chars
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| c.iter().collect())
            .collect();
        chunks.join("-")
    };
    let mut all = parts(&name);
    let first = all.first()?;
    if arguments.is_empty() && NO_ARG_ALGORITHMS.contains(&first.to_uppercase().as_str()) {
        return Some(format!("'{first}'"));
    }
    let size_and_mode: Vec<_> = arguments
        .iter()
        .flat_map(|argument| {
            let text = argument
                .str_value()
                .filter(|_| argument.is(Kind::Str))
                .unwrap_or_else(|| argument.source());
            parts(&text.replace([':', '\''], ""))
        })
        .collect();
    if size_and_mode.is_empty() {
        all.push("cbc".to_owned());
    }
    all.extend(size_and_mode);
    all.truncate(3);
    Some(format!("'{}'", all.join("-")))
}

fn replacement_arguments(
    algorithm: Node<'_>,
    class: Node<'_>,
    arguments: &[Node<'_>],
) -> Option<String> {
    if algorithm.source() == "OpenSSL::Cipher::Cipher" {
        return arguments.first().map(|first| first.source().to_owned());
    }
    let name = algorithm.loc_name()?.source();
    if class.source() == "OpenSSL::Cipher" {
        return cipher_arguments(name, arguments);
    }
    let sources = arguments
        .iter()
        .map(|argument| argument.source().to_owned());
    let all: Vec<_> = std::iter::once(format!("'{name}'"))
        .chain(sources)
        .collect();
    Some(all.join(", "))
}

impl<'a> Cop<'a> for DeprecatedOpenSSLConstant {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        if arguments
            .iter()
            .any(|arg| arg.kind().is_variable() || arg.is_call() || arg.is(Kind::Const))
        {
            return;
        }
        let Some((algorithm, class)) = algorithm_constant(node) else {
            return;
        };
        let (Some(selector), Some(dot)) = (node.loc_selector(), node.loc_dot()) else {
            return;
        };
        let Some(replacement) = replacement_arguments(algorithm, class, &arguments) else {
            return;
        };
        let method = selector.source();
        let message = format!(
            "Use `{}.{method}({replacement})` instead of `{}`.",
            class.source(),
            node.source()
        );
        cx.add(node, message, |fix| {
            for part in [LocKey::DoubleColon, LocKey::Name] {
                if let Some(range) = algorithm.loc(part) {
                    fix.remove(range);
                }
            }
            fix.replace(
                cx.range(dot.end_pos(), node.end_pos()),
                format!("{method}({replacement})"),
            );
        });
    }
}

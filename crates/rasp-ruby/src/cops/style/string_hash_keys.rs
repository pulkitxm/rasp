use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::inspect_str;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Pair],
    autocorrect: true,
    make: |_| Box::new(StringHashKeys),
    ..CopDef::new("Style/StringHashKeys")
};

const PIPELINES: &[&str] = &[
    "pipeline",
    "pipeline_r",
    "pipeline_rw",
    "pipeline_start",
    "pipeline_w",
];
const CAPTURES: &[&str] = &[
    "capture2",
    "capture2e",
    "capture3",
    "popen2",
    "popen2e",
    "popen3",
];

struct StringHashKeys;

fn is_received_by(call: Option<Node<'_>>, constant: &str, methods: &[&str]) -> bool {
    call.is_some_and(|call| {
        call.is(Kind::Send)
            && call.is_method_in(methods)
            && call.receiver().is_some_and(|n| n.is_global_const(constant))
    })
}

fn is_receiving_environment(pair: Node<'_>) -> bool {
    let call = pair.ancestors().nth(1);
    is_received_by(call, "IO", &["popen"])
        || is_received_by(call, "Open3", CAPTURES)
        || is_received_by(pair.ancestors().nth(2), "Open3", PIPELINES)
        || is_received_by(call, "Kernel", &["spawn", "system"])
        || call.is_some_and(|call| {
            call.is(Kind::Send)
                && (call.is_method_in(&["gsub", "gsub!"])
                    || (call.receiver().is_none() && call.is_method_in(&["spawn", "system"])))
        })
}

fn symbol(key: Node<'_>) -> Option<String> {
    let is_ascii = key.child(0).bytes().is_some_and(<[u8]>::is_ascii);
    if key.src().binary().is_some() && !is_ascii {
        return Some(format!(":{}", inspect_str(key)));
    }
    key.str_value()
        .map(|name| Value::Sym(name.to_owned()).inspect())
}

impl<'a> Cop<'a> for StringHashKeys {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(key) = node
            .key()
            .filter(|key| key.is(Kind::Str) && !key.is_heredoc())
        else {
            return;
        };
        let Some(symbol) = symbol(key).filter(|_| !is_receiving_environment(node)) else {
            return;
        };
        let message = "Prefer symbols instead of strings as hash keys.";
        cx.add(key, message, |fix| {
            fix.replace(key, symbol);
        });
    }
}

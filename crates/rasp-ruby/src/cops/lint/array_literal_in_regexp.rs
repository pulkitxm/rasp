use crate::ast::{Child, Node, int_text};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr, Kind::Dsym, Kind::Xstr, Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(ArrayLiteralInRegexp),
    ..CopDef::new("Lint/ArrayLiteralInRegexp")
};

struct ArrayLiteralInRegexp;

const LITERALS: &[Kind] = &[
    Kind::Str,
    Kind::Sym,
    Kind::Int,
    Kind::Float,
    Kind::True,
    Kind::False,
    Kind::Nil,
];

fn value_text(node: Node<'_>) -> String {
    match node.child(0) {
        Child::Str(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        Child::Sym(name) => name.to_owned(),
        Child::Int(digits) => int_text(digits),
        child @ Child::Float(_) => child
            .float()
            .map_or_else(String::new, |number| Value::Float(number).to_string()),
        Child::None | Child::Node(_) => node.source().to_owned(),
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let escaped = match c {
            '\n' => 'n',
            '\t' => 't',
            '\r' => 'r',
            '\x0c' => 'f',
            '\x0b' => 'v',
            _ if " #$()*+-.?[\\]^{|}".contains(c) => c,
            _ => {
                out.push(c);
                continue;
            }
        };
        out.extend(['\\', escaped]);
    }
    out
}

impl<'a> Cop<'a> for ArrayLiteralInRegexp {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is(Kind::Regexp) {
            return;
        }
        for interpolation in node.child_nodes().filter(|n| n.is(Kind::Begin)) {
            let Some(array) = interpolation
                .last_child()
                .node()
                .filter(|last| last.is(Kind::Array))
            else {
                continue;
            };
            if !array.child_nodes().all(|value| value.is_any(LITERALS)) {
                cx.offense(
                    interpolation,
                    "Use alternation or a character class instead of interpolating an array in a \
                     regexp.",
                );
                continue;
            }
            let values: Vec<_> = array.child_nodes().map(value_text).collect();
            let escaped: Vec<_> = values.iter().map(|value| escape(value)).collect();
            let (message, replacement) = if values.iter().all(|value| value.chars().count() == 1) {
                (
                    "Use a character class instead of interpolating an array in a regexp.",
                    format!("[{}]", escaped.concat()),
                )
            } else {
                (
                    "Use alternation instead of interpolating an array in a regexp.",
                    format!("(?:{})", escaped.join("|")),
                )
            };
            cx.add(interpolation, message, |fix| {
                fix.replace(interpolation, replacement);
            });
        }
    }
}

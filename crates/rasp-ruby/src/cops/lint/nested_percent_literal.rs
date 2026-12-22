use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    make: |_| Box::new(NestedPercentLiteral),
    ..CopDef::new("Lint/NestedPercentLiteral")
};

struct NestedPercentLiteral;

const MSG: &str = "Within percent literals, nested percent literals do not function and may be \
                   unwanted in the result.";

crate::regexes! {
    PERCENT_LITERAL = r"\A%[iIqQrswWx]?\W";
    FORMAT_SEQUENCE = r"\A%(?:%|(?:[\ \#0+-]|\d+\$)*
        (?:(?:(?:\d+|\*(?:\d+\$)?|\#\{.*?\})?(?:\.(?:\d+|\*(?:\d+\$)?|\#\{.*?\})?)?(?:<\w+>)?
             |(?:\d+|\*(?:\d+\$)?|\#\{.*?\})?<\w+>(?:\.(?:\d+|\*(?:\d+\$)?|\#\{.*?\})?)?
             |<\w+>(?:[\ \#0+-]|\d+\$)*(?:\d+|\*(?:\d+\$)?|\#\{.*?\})?
              (?:\.(?:\d+|\*(?:\d+\$)?|\#\{.*?\})?)?
           )[bBdiouxXeEfgGaAcps]
          |(?:\d+|\*(?:\d+\$)?|\#\{.*?\})?(?:\.(?:\d+|\*(?:\d+\$)?|\#\{.*?\})?)?
           (?<!\#)\{\w+\}
        ))\z", "x";
}

fn is_percent_literal(element: Node<'_>) -> bool {
    let text = match element.child(0) {
        Child::Str(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        child => child.sym().unwrap_or_default().to_owned(),
    };
    PERCENT_LITERAL.is_match(&text) && !FORMAT_SEQUENCE.is_match(&text)
}

impl<'a> Cop<'a> for NestedPercentLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_percent_literal() && node.child_nodes().any(is_percent_literal) {
            cx.offense(node, MSG);
        }
    }
}

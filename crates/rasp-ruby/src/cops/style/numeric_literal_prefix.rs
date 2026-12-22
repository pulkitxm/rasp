use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::integer_node::integer_part;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Int],
    autocorrect: true,
    make: |_| Box::new(NumericLiteralPrefix),
    ..CopDef::new("Style/NumericLiteralPrefix")
};

struct NumericLiteralPrefix;

crate::regexes! {
    ZERO_ONLY = r"^0[Oo][0-7]+$";
    OCTAL = r"^0O?[0-7]+$";
    HEX = r"^0X[0-9A-F]+$";
    BINARY = r"^0B[01]+$";
    DECIMAL = r"^0[dD][0-9]+$";
}

fn check(cx: &Cx<'_>, literal: &str) -> Option<(&'static str, usize, &'static str)> {
    let is_zero_only = cx.config.str("EnforcedOctalStyle") == Some("zero_only");
    if is_zero_only && ZERO_ONLY.is_match(literal) {
        Some(("Use 0 for octal literals.", 2, "0"))
    } else if !is_zero_only && OCTAL.is_match(literal) {
        let size = if literal.starts_with("0O") { 2 } else { 1 };
        Some(("Use 0o for octal literals.", size, "0o"))
    } else if HEX.is_match(literal) {
        Some(("Use 0x for hexadecimal literals.", 2, "0x"))
    } else if BINARY.is_match(literal) {
        Some(("Use 0b for binary literals.", 2, "0b"))
    } else if DECIMAL.is_match(literal) {
        Some(("Do not use prefixes for decimal literals.", 2, ""))
    } else {
        None
    }
}

impl<'a> Cop<'a> for NumericLiteralPrefix {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((message, size, prefix)) = check(cx, integer_part(node)) else {
            return;
        };
        cx.add(node, message, |fix| {
            let source = node.source();
            let digits = source.trim_start_matches(['+', '-']);
            let begin = node.begin_pos() + source.len() - digits.len();
            fix.replace(
                cx.range(begin, node.end_pos()),
                format!("{prefix}{}", &digits[size..]),
            );
        });
    }
}

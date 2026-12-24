use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::syntax::{
    IntegerLiteralExprSyntax, Kinds, Syntax, SyntaxKind, SyntaxRewriter, TokenKind,
};

pub struct GroupNumericLiterals<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for GroupNumericLiterals<'a> {
    const NAME: &'static str = "GroupNumericLiterals";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::IntegerLiteralExpr]);
    const PROMISE: Promise = Promise::SameDigits;

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(literal_expr) = node.as_::<IntegerLiteralExprSyntax<'a>>() else {
            return self.visit_children(node);
        };
        let literal = literal_expr.literal();
        let Some(grouped) = grouped_literal(literal.text()) else {
            return node;
        };
        node.with(
            IntegerLiteralExprSyntax::LITERAL,
            Some(*literal.with_text(TokenKind::IntegerLiteral, &grouped)),
        )
    }
}

fn grouped_literal(original: &str) -> Option<String> {
    if original.contains('_') || original.starts_with("0o") {
        return None;
    }
    let (prefix, digits, minimum_digits, stride) = if let Some(digits) = original.strip_prefix("0x")
    {
        ("0x", digits, 8, 4)
    } else if let Some(digits) = original.strip_prefix("0b") {
        ("0b", digits, 10, 8)
    } else {
        ("", original, 7, 3)
    };
    (digits.len() >= minimum_digits).then(|| format!("{prefix}{}", grouped_digits(digits, stride)))
}

fn grouped_digits(digits: &str, stride: usize) -> String {
    let mut grouped = String::with_capacity(digits.len() + digits.len().div_ceil(stride));
    for (index, digit) in digits.char_indices() {
        if index > 0 && (digits.len() - index).is_multiple_of(stride) {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::GroupNumericLiterals;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting;

    #[test]
    fn numeric_grouping() {
        assert_formatting(
            GroupNumericLiterals::NAME,
            r#"
        let a = 9876543210
        let b = 1234
        let c = 0x34950309233
        let d = -0x34242
        let e = 0b10010010101
        let f = 0b101
        let g = 11_15_1999
        let h = 0o21743
        let i = -53096828347
        let j = 0000123
        let k = 0x00000012
        let l = 0x0000012
        let m = 0b00010010101
        let n = [
          0xff00ff00,  // comment
          0x00ff00ff,  // comment
        ]
        "#,
            r#"
        let a = 9_876_543_210
        let b = 1234
        let c = 0x349_5030_9233
        let d = -0x34242
        let e = 0b100_10010101
        let f = 0b101
        let g = 11_15_1999
        let h = 0o21743
        let i = -53_096_828_347
        let j = 0_000_123
        let k = 0x0000_0012
        let l = 0x0000012
        let m = 0b000_10010101
        let n = [
          0xff00_ff00,  // comment
          0x00ff_00ff,  // comment
        ]
        "#,
        );
    }
}

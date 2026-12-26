use crate::token::TokenKind;
use crate::{BYTE_ORDER_MARK, Error, Options, Result, scanner};

const PER_SOURCE_BYTE: u64 = 50;
const PER_TOKEN: u64 = 450;
const PER_COMMENT: u64 = 350;
const PER_OUTPUT_BYTE: u64 = 6;
const INDENT: u64 = 2;
const DEEPEST_ANGLE: u64 = 1000;

pub(crate) const MIB: u64 = 1 << 20;

pub fn estimated_memory(source: &str, options: &Options) -> Result<u64> {
    let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
    let bytes = text.len() as u64;
    let limit = options.memory_limit.unwrap_or(u64::MAX);
    let by_size = bytes.saturating_mul(PER_SOURCE_BYTE);
    if by_size > limit {
        return Err(over(by_size, limit));
    }
    let scanned = scanner::scan(text, &options.features())
        .map_err(|error| error.moved(source.len() - text.len()))?;
    let mut depth = 0_u64;
    let mut angle = 0_u64;
    let mut arrows = 0_u64;
    let mut outer = Vec::new();
    let mut output = bytes;
    for token in &scanned.tokens {
        if matches!(
            token.kind,
            TokenKind::Semicolon | TokenKind::OpenBrace | TokenKind::CloseBrace
        ) {
            angle = 0;
            arrows = 0;
        }
        let breaks_line = match token.kind {
            TokenKind::OpenBrace
            | TokenKind::OpenBracket
            | TokenKind::OpenParen
            | TokenKind::InterpolationExpression => {
                depth += 1;
                outer.push(arrows);
                token.kind != TokenKind::OpenParen
            }
            TokenKind::CloseBrace | TokenKind::CloseBracket | TokenKind::CloseParen => {
                depth = depth.saturating_sub(1);
                arrows = outer.pop().unwrap_or_default();
                token.kind != TokenKind::CloseParen
            }
            TokenKind::Lt => {
                angle += 1;
                true
            }
            TokenKind::Arrow => {
                arrows += 1;
                true
            }
            TokenKind::Gt => {
                angle = angle.saturating_sub(1);
                true
            }
            TokenKind::GtGt => {
                angle = angle.saturating_sub(2);
                true
            }
            TokenKind::GtGtGt => {
                angle = angle.saturating_sub(3);
                true
            }
            TokenKind::Comma => {
                arrows = outer.last().copied().unwrap_or_default();
                true
            }
            TokenKind::Semicolon => true,
            _ => false,
        };
        let lines = u64::from(breaks_line) + u64::from(token.comment_count);
        let columns = depth + (angle + arrows).min(DEEPEST_ANGLE);
        output = output.saturating_add(columns.saturating_mul(INDENT).saturating_mul(lines));
    }
    let needed = by_size
        .saturating_add(PER_TOKEN.saturating_mul(scanned.tokens.len() as u64))
        .saturating_add(PER_COMMENT.saturating_mul(scanned.comments.len() as u64))
        .saturating_add(PER_OUTPUT_BYTE.saturating_mul(output));
    if needed > limit {
        return Err(over(needed, limit));
    }
    Ok(needed)
}

fn over(needed: u64, limit: u64) -> Error {
    Error::OverMemory {
        needed: needed.div_ceil(MIB),
        limit: limit / MIB,
    }
}

#[cfg(test)]
mod tests {
    use super::{MIB, estimated_memory};
    use crate::{Error, Options, format};

    fn limited(limit: u64) -> Options {
        Options {
            memory_limit: Some(limit * MIB),
            ..Options::default()
        }
    }

    #[test]
    fn refuses_a_file_that_needs_more_than_the_limit_before_parsing_it() {
        let large = "var v = f( 1 , [ 2 ] );\n".repeat(20_000);
        let found = format(&large, &limited(16));
        assert!(
            matches!(found, Err(Error::OverMemory { needed, limit: 16 }) if needed > 16),
            "{found:?}"
        );
        assert!(estimated_memory(&large, &limited(512)).is_ok_and(|needed| needed > 16 * MIB));
        let broken = "(".repeat(10_000_000);
        assert!(matches!(
            estimated_memory(&broken, &limited(16)),
            Err(Error::OverMemory { .. })
        ));
    }

    #[test]
    fn counts_the_output_that_nested_type_arguments_add() {
        let nested = format!("{}B{} x;\n", "A<".repeat(400), ">".repeat(400)).repeat(20);
        let found = estimated_memory(&nested, &Options::default()).unwrap_or_default();
        assert!(found > 20 * MIB, "{found}");
        let compared = "var a = [b < c, d < e];\n".repeat(2_000);
        let found = estimated_memory(&compared, &Options::default()).unwrap_or_default();
        assert!(found < 32 * MIB, "{found}");
    }

    #[test]
    fn counts_the_arrows_of_one_element_and_not_of_its_siblings() {
        let arms = format!(
            "var v = switch (x) {{\n{}}};\n",
            "1 => 'v',\n".repeat(20_000)
        );
        let found = estimated_memory(&arms, &Options::default()).unwrap_or_default();
        assert!(found < 100 * MIB, "{found}");
        let nested = format!(
            "var v = {}f({});\n",
            "() => ".repeat(400),
            "1, ".repeat(5_000)
        );
        let found = estimated_memory(&nested, &Options::default()).unwrap_or_default();
        assert!(found > 20 * MIB, "{found}");
    }

    #[test]
    fn counts_every_comment() {
        let comments = "//\n".repeat(100_000);
        let found = estimated_memory(&comments, &Options::default()).unwrap_or_default();
        assert!(found > 100_000 * 500, "{found}");
    }

    #[test]
    fn counts_the_output_that_deep_nesting_adds() {
        let flat = "a();\n".repeat(20_000);
        let deep = format!(
            "void f() {{{}{}{}}}\n",
            "{".repeat(100),
            "a();\n".repeat(20_000),
            "}".repeat(100)
        );
        let options = Options::default();
        let flat = estimated_memory(&flat, &options).unwrap_or_default();
        let deep = estimated_memory(&deep, &options).unwrap_or_default();
        assert!(deep > flat + 20 * MIB, "{flat} {deep}");
    }
}

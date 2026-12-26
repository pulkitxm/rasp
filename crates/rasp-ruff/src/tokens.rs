use ruff_python_ast::token::{Token, TokenKind};

const SAFE_TO_PARSE: usize = 3000;
const SAFE_LENGTH: usize = 1 << 20;
const SURELY_SHALLOW: usize = 500;

pub(crate) fn may_nest_deeply(text: &str) -> bool {
    if text.len() > SAFE_LENGTH {
        return true;
    }
    let opens = text
        .as_bytes()
        .chunks(255)
        .map(|chunk| {
            let opens = |byte: &u8| matches!(byte, b'(' | b'[' | b'{' | b'.' | b'-' | b'+' | b'~');
            let count = chunk.iter().map(|byte| u8::from(opens(byte))).sum::<u8>();
            usize::from(count)
        })
        .sum::<usize>();
    let words = |word: &str| text.matches(word).count();
    opens + words("not") + words("lambda") + words("await") > SAFE_TO_PARSE
}

pub(crate) fn is_shallow(tokens: &[Token]) -> bool {
    let mut indents = 0_usize;
    let mut brackets = 0_usize;
    let mut chain = 0_usize;
    let mut deepest = 0;
    for token in tokens {
        match token.kind() {
            TokenKind::Indent => indents += 1,
            TokenKind::Dedent => indents = indents.saturating_sub(1),
            TokenKind::Newline | TokenKind::Comma | TokenKind::Semi => chain = 0,
            TokenKind::Lpar | TokenKind::Lsqb | TokenKind::Lbrace => {
                brackets += 1;
                chain += 1;
            }
            TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace => {
                brackets = brackets.saturating_sub(1);
            }
            TokenKind::Dot
            | TokenKind::Ellipsis
            | TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Tilde
            | TokenKind::Not
            | TokenKind::Lambda
            | TokenKind::Await => chain += 1,
            _ => continue,
        }
        deepest = deepest.max(indents + brackets + chain);
    }
    deepest <= SURELY_SHALLOW
}

pub(crate) fn may_break(text: &str, tokens: &[Token]) -> bool {
    text.contains(['#', '*'])
        || tokens.iter().any(|token| {
            matches!(
                token.kind(),
                TokenKind::FStringStart | TokenKind::TStringStart | TokenKind::ColonEqual
            )
        })
}

#[cfg(test)]
mod tests {
    use ruff_python_parser::parse_module;

    use super::{is_shallow, may_break, may_nest_deeply};

    #[test]
    fn deep_text_is_scanned_before_it_is_parsed() {
        for (open, close) in [("(", ")"), ("[", "]"), ("{", "}"), ("not ", ""), ("-", "")] {
            let nested =
                |depth: usize| format!("x = {}1{}\n", open.repeat(depth), close.repeat(depth));
            assert!(may_nest_deeply(&nested(3001)), "{open}");
            assert!(!may_nest_deeply(&nested(900)), "{open}");
        }
        let indented: String = (0..1500)
            .map(|at| format!("{}if x:\n", " ".repeat(at)))
            .collect();
        assert!(may_nest_deeply(&format!(
            "{indented}{}pass\n",
            " ".repeat(1500)
        )));
    }

    #[test]
    fn only_shallow_tokens_skip_the_exact_scan() {
        let shallow = |text: &str| is_shallow(parse_module(text).unwrap().tokens());
        assert!(shallow("def f(a, *b):\n    return a.b.c[1](2)\n"));
        assert!(shallow(&"x = [1, (2, 3)]\n".repeat(2000)));
        assert!(shallow(&format!("x = [{}]\n", "a.b, ".repeat(2000))));
        assert!(!shallow(&format!(
            "x = {}1{}\n",
            "(".repeat(501),
            ")".repeat(501)
        )));
        assert!(!shallow(&format!("x = a{}\n", ".b".repeat(501))));
        assert!(!shallow(&format!("x = {}1\n", "not ".repeat(501))));
        let indented: String = (0..501)
            .map(|at| format!("{}if x:\n", " ".repeat(at)))
            .collect();
        assert!(!shallow(&format!("{indented}{}pass\n", " ".repeat(501))));
    }
    #[test]
    fn a_layout_that_can_break_is_read_again() {
        let breaks = |text: &str| may_break(text, parse_module(text).unwrap().tokens());
        assert!(!breaks("x = (1, 'f\"')\n"));
        for text in [
            "x = (  # why\n    1)\n",
            "f(*x)\n",
            "x = F'{y}'\n",
            "x = rf'{y}'\n",
            "(x := 1)\n",
        ] {
            assert!(breaks(text), "{text}");
        }
    }
}

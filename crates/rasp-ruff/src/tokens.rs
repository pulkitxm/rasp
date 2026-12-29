use ruff_python_ast::token::{Token, TokenKind};
use ruff_text_size::Ranged as _;

const SAFE_TO_PARSE: usize = 3000;
const SAFE_LENGTH: usize = 1 << 20;
const SURELY_SHALLOW: usize = 500;

pub(crate) fn may_nest_deeply(text: &str) -> bool {
    if text.len() > SAFE_LENGTH {
        return true;
    }
    if most_levels(text.as_bytes()) <= SAFE_TO_PARSE {
        return false;
    }
    let opens = |byte: &u8| matches!(byte, b'(' | b'[' | b'{' | b'.' | b'-' | b'+' | b'~');
    let opens = text.bytes().filter(opens).count();
    let words = |word: &str| text.matches(word).count();
    opens + words("not") + words("lambda") + words("await") > SAFE_TO_PARSE
}

fn most_levels(text: &[u8]) -> usize {
    let may_open = |(byte, next): (&u8, &u8)| {
        let (byte, next) = (*byte, *next);
        let is_mark = (byte == b'(')
            | (byte == b'[')
            | (byte == b'{')
            | (byte == b'.')
            | (byte == b'-')
            | (byte == b'+')
            | (byte == b'~');
        let is_in_a_word = ((byte == b'o') & (next == b't'))
            | ((byte == b'm') & (next == b'b'))
            | ((byte == b'w') & (next == b'a'));
        u8::from(is_mark | is_in_a_word)
    };
    let following = text.get(1..).unwrap_or_default();
    let pairs = text.chunks(255).zip(following.chunks(255));
    let counted: usize = pairs
        .map(|(bytes, next)| usize::from(bytes.iter().zip(next).map(may_open).sum::<u8>()))
        .sum();
    counted + 1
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

pub(crate) fn may_move(text: &str, tokens: &[Token]) -> bool {
    let mut before = TokenKind::Newline;
    let mut last = TokenKind::Newline;
    let mut is_commented = false;
    let mut is_target = false;
    let mut is_looped = false;
    let mut is_grouped = false;
    let mut depth = 0_usize;
    let mut strings = 0_usize;
    for token in tokens {
        let kind = token.kind();
        let written = || text.get(token.range().to_std_range()).unwrap_or_default();
        match kind {
            TokenKind::Comment => {
                if ["fmt:", "yapf:"]
                    .iter()
                    .any(|mark| written().contains(mark))
                {
                    return true;
                }
                if is_target || strings > 0 {
                    return true;
                }
                is_commented = true;
                continue;
            }
            TokenKind::NonLogicalNewline => continue,
            TokenKind::For => is_target = true,
            TokenKind::In => is_looped = std::mem::take(&mut is_target),
            TokenKind::Newline => (is_looped, is_grouped) = (false, false),
            TokenKind::Lpar if (before, last) == (TokenKind::With, TokenKind::Lpar) => return true,
            TokenKind::Lpar if last == TokenKind::Await => return true,
            TokenKind::Lpar if last == TokenKind::With => is_grouped = true,
            TokenKind::As if is_grouped && (last, depth) == (TokenKind::Rpar, 0) => return true,
            TokenKind::String | TokenKind::FStringStart | TokenKind::TStringStart
                if is_looped
                    && matches!(
                        last,
                        TokenKind::String | TokenKind::FStringEnd | TokenKind::TStringEnd
                    ) =>
            {
                return true;
            }
            TokenKind::String | TokenKind::FStringStart | TokenKind::TStringStart
                if (before, last) == (TokenKind::Lpar, TokenKind::Lpar)
                    && ["\"\"\"", "'''"]
                        .iter()
                        .any(|quotes| written().contains(quotes)) =>
            {
                return true;
            }
            _ => {}
        }
        match kind {
            TokenKind::Lpar | TokenKind::Lsqb | TokenKind::Lbrace => depth += 1,
            TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace => {
                depth = depth.saturating_sub(1);
            }
            TokenKind::FStringStart | TokenKind::TStringStart => strings += 1,
            TokenKind::FStringEnd | TokenKind::TStringEnd => strings = strings.saturating_sub(1),
            _ => {}
        }
        if std::mem::take(&mut is_commented)
            && (splits(last, kind) || starts_with_a_group(before, last, kind))
        {
            return true;
        }
        before = std::mem::replace(&mut last, kind);
    }
    false
}

const fn starts_with_a_group(before: TokenKind, opener: TokenKind, after: TokenKind) -> bool {
    let is_called = matches!(
        before,
        TokenKind::Identifier | TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace
    );
    matches!((opener, after), (TokenKind::Lpar, TokenKind::Lpar)) && !is_called
}

const fn splits(before: TokenKind, after: TokenKind) -> bool {
    match before {
        TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent | TokenKind::Comma => false,
        TokenKind::Lpar | TokenKind::Lsqb | TokenKind::Lbrace => {
            matches!(after, TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace)
        }
        _ => !matches!(after, TokenKind::Newline | TokenKind::EndOfFile),
    }
}

#[cfg(test)]
mod tests {
    use ruff_python_parser::parse_module;

    use super::{is_shallow, may_break, may_move, may_nest_deeply, most_levels};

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
    fn no_level_is_missed_by_the_quick_count() {
        for word in [
            "(", "[", "{", ".", "-", "+", "~", "not ", "lambda ", "await ",
        ] {
            for before in ["", "a", "ab"] {
                let text = |times: usize| format!("{before}{}", word.repeat(times));
                assert!(most_levels(text(2999).as_bytes()) >= 2999, "{word}");
                assert!(!may_nest_deeply(&text(3000)), "{word}");
                assert!(may_nest_deeply(&text(3001)), "{word}");
            }
        }
        assert!(!may_nest_deeply(&"other\n".repeat(5000)));
        assert!(most_levels("both\n".repeat(1000).as_bytes()) >= 1000);
        assert_eq!(most_levels("x = y\n".repeat(1000).as_bytes()), 1);
        assert_eq!(most_levels(b""), 1);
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

    #[test]
    fn only_odd_places_can_take_a_second_run() {
        let moves = |text: &str| may_move(text, parse_module(text).unwrap().tokens());
        for text in [
            "# a\nx = 1  # b\n# c\nif x:  # d\n    # e\n    y = 2\n# f\nz = 3\n# g\n",
            "x = [  # a\n    1,  # b\n    # c\n    2,\n    # d\n]\n",
            "x = f((a, b), ('c', 1))\n",
            "with (a, b):\n    pass\n",
            "with (\n    # a\n    f(b) as c,\n    (d) as e,\n):\n    pass\n",
            "with f(a) as b:\n    pass\n",
            "x = f(\n    # a\n    (b) + 1\n)\n",
            "x = [\n    # a\n    (b, c),\n]\n",
            "for a in b:\n    c = 'd' 'e'\n",
            "x = await f((a))  # b\n",
        ] {
            assert!(!moves(text), "{text}");
        }
        for text in [
            "x = (1  # a\n    + 2)\n",
            "x = [1  # a\n]\n",
            "x = (\n    # a\n)\n",
            "x = [a for a in # b\n    (c)]\n",
            "x = [a for a,\n# b\nc in d]\n",
            "with ((a, b)):\n    pass\n",
            "# fmt: off\nx = 1\n",
            "x = 1 # fmt: skip\n",
            "x = f((\n'''a\n'''))\n",
            "x = f((f'''a\n'''))\n",
            "x = await (a)\n",
            "x = await (a for b in c)\n",
            "x = (\n    # a\n    (b) + 1)\n",
            "if (  # a\n    (b)) and c:\n    pass\n",
            "x = f'{  # a\n    b}'\n",
            "with (a) as b:\n    pass\n",
            "with (f(a)[1]) as (b):\n    pass\n",
            "for a in 'b' 'c':\n    pass\n",
        ] {
            assert!(moves(text), "{text}");
        }
    }
}

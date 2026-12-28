use crate::kinds::{Kind, Kw, TT};
use crate::line::UnwrappedLine;
use crate::token::Tok;
use crate::token_passes::is_foundation_identifier;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outlook {
    Nothing,
    OnlyWhereALineStarts,
    Open,
}

pub fn outlook(tokens: &[Tok<'_>]) -> Outlook {
    let mut starts_a_line = true;
    let mut is_directive = false;
    let mut holds_a_brace = false;
    let mut place = 0_usize;
    let mut saw_for = false;
    let mut previous: Option<Tok<'_>> = None;
    let mut result = Outlook::Nothing;
    for (index, &tok) in tokens.iter().enumerate() {
        starts_a_line |= index == 0 || tok.has_unescaped_newline.get();
        if tok.is(Kind::Comment) {
            continue;
        }
        if std::mem::take(&mut starts_a_line) {
            if is_directive || tok.is(Kind::Hash) {
                previous = None;
            }
            is_directive = tok.is(Kind::Hash);
            holds_a_brace = false;
            place = 0;
        }
        saw_for |= tok.is(Kind::KwFor);
        holds_a_brace |= tok.is(Kind::LBrace);
        let starts_a_macro_body = is_directive && place == 3;
        place += 1;
        let before = previous.replace(tok).filter(|_| !starts_a_macro_body);
        let rest = tokens.get(index + 1..).unwrap_or_default();
        result = result.max(match tok.kind.get() {
            Kind::Plus | Kind::Minus if is_directive && !holds_a_brace => Outlook::Nothing,
            Kind::Plus | Kind::Minus => Outlook::OnlyWhereALineStarts,
            Kind::LSquare if holds_one_token(rest) => Outlook::Nothing,
            Kind::LSquare if is_a_plain_index(rest) => behind(before),
            Kind::Caret => behind(before),
            Kind::At | Kind::LSquare => Outlook::Open,
            _ if speaks_objc(tok, before, saw_for, rest) => Outlook::Open,
            _ => Outlook::Nothing,
        });
        if result == Outlook::Open {
            break;
        }
    }
    result
}

pub fn starts_with_an_operator(line: &UnwrappedLine<'_>) -> bool {
    let first = line.tokens.iter().find(|node| !node.tok.is(Kind::Comment));
    first.is_some_and(|first| {
        first
            .tok
            .is((Kind::Plus, Kind::Minus, Kind::Caret, Kind::LSquare))
    }) || line
        .tokens
        .iter()
        .flat_map(|node| &node.children)
        .any(starts_with_an_operator)
}

fn speaks_objc(tok: Tok<'_>, before: Option<Tok<'_>>, saw_for: bool, rest: &[Tok<'_>]) -> bool {
    tok.is((
        Kw::NsClosedEnum,
        Kw::NsEnum,
        Kw::NsErrorEnum,
        Kw::NsOptions,
        TT::ObjCStringLiteral,
    )) || (saw_for && tok.is(Kw::In))
        || (tok.is(Kind::Colon)
            && before.is_none_or(|before| before.has_ident.get())
            && may_follow_a_selector(rest))
        || (tok.kind.get().is_any_identifier() && is_foundation_identifier(tok.text.get()))
}

fn behind(before: Option<Tok<'_>>) -> Outlook {
    let is_an_operand = before
        .is_some_and(|before| before.is((Kind::NumericConstant, Kind::RSquare, Kind::Identifier)));
    if is_an_operand {
        Outlook::OnlyWhereALineStarts
    } else {
        Outlook::Open
    }
}

fn holds_one_token(rest: &[Tok<'_>]) -> bool {
    match rest {
        [first, ..] if first.is(Kind::RSquare) => true,
        [first, second, ..] => {
            second.is(Kind::RSquare)
                && second.newlines_before.get() == 0
                && (first.has_ident.get() || first.is((Kind::Identifier, Kind::NumericConstant)))
        }
        _ => false,
    }
}

fn is_a_plain_index(rest: &[Tok<'_>]) -> bool {
    let mut open = vec![Kind::RSquare];
    for tok in rest {
        match tok.kind.get() {
            Kind::LSquare => open.push(Kind::RSquare),
            Kind::LParen => open.push(Kind::RParen),
            Kind::Colon | Kind::Question | Kind::LBrace | Kind::RBrace | Kind::Semi => {
                return false;
            }
            kind @ (Kind::RSquare | Kind::RParen) => {
                if open.pop() != Some(kind) {
                    return false;
                }
                if open.is_empty() {
                    return true;
                }
            }
            _ if tok.is(Kind::Hash) && tok.has_unescaped_newline.get() => return false,
            _ => {}
        }
    }
    false
}

fn may_follow_a_selector(rest: &[Tok<'_>]) -> bool {
    let mut code = rest.iter().filter(|tok| !tok.is(Kind::Comment));
    code.next().is_some_and(|next| {
        next.is((Kind::RParen, Kind::Comma, Kind::Hash))
            || (next.has_ident.get()
                && code
                    .next()
                    .is_some_and(|after| after.is((Kind::Colon, Kind::Hash))))
    })
}

#[cfg(test)]
mod tests {
    use super::{Outlook, outlook};
    use crate::analyzer::{Analyzer, Context, Env, process};
    use crate::line::Line;
    use crate::passes::is_likely_objc_header;
    use crate::presets::llvm_style;
    use crate::replacements::Replacements;
    use crate::style::{FormatStyle, LanguageKind};
    use crate::token_passes::ObjCHeaderStyleGuesser;

    #[derive(Default)]
    struct WithoutAShortcut {
        guesser: ObjCHeaderStyleGuesser,
        outlook: Option<Outlook>,
    }

    impl Analyzer for WithoutAShortcut {
        fn analyze<'a>(
            &mut self,
            context: &Context<'a, '_>,
            style: &mut FormatStyle,
            lines: &[Line<'a>],
        ) -> (Replacements, u32) {
            self.outlook = Some(outlook(context.tokens));
            self.guesser.analyze(context, style, lines)
        }
    }

    fn full(code: &str) -> (bool, Option<Outlook>) {
        let mut analyzer = WithoutAShortcut::default();
        let style = llvm_style(LanguageKind::Cpp);
        process(&Env::new(code, "a.h"), &style, false, &mut analyzer);
        (analyzer.guesser.is_objc, analyzer.outlook)
    }

    #[test]
    fn plain_headers_are_decided_from_their_tokens() {
        for code in [
            "int a[3];\nstruct b {\n  int c : 3, d[N];\n};\n",
            "#define A (-1)\n#define B(x) [x] = #x\nenum { C, D };\n",
            "static inline int a(int *b) { return b[0]; }\n",
        ] {
            assert_eq!(full(code), (false, Some(Outlook::Nothing)), "{code}");
        }
        let code = "static inline int a(int b) { return b ^ (b - 1); }\n";
        assert_eq!(full(code), (false, Some(Outlook::OnlyWhereALineStarts)));
    }

    #[test]
    fn objective_c_is_still_found() {
        for code in [
            "@interface A\n@end\n",
            "- (void)a;\n",
            "int a;\n#define B 1\n+ (int)a;\n",
            "#define A struct { - (void)a; }\n",
            "void a() { [b c:d]; }\n",
            "void a() { if (b)\n[c d]; }\n",
            "#define A [b c]\n",
            "void a() { for (id b in c) d(); }\n",
            "int (^a)(int);\n",
            "NSString *a;\n",
            "typedef NS_ENUM(int, a) { b };\n",
        ] {
            assert!(full(code).0, "{code}");
            assert!(is_likely_objc_header(code, "a.h"), "{code}");
        }
    }

    #[test]
    fn the_shortcut_never_changes_the_answer() {
        const WORDS: [&str; 44] = [
            "-",
            "+",
            "^",
            "[",
            "]",
            ":",
            "{",
            "}",
            "(",
            ")",
            ",",
            ";",
            "\n",
            "a",
            "a",
            "1",
            "[a b]",
            "[a b:c]",
            "a[b]",
            "a[b - c]",
            "in",
            "for (",
            "else",
            "return",
            "if",
            "^{",
            "(^",
            "a:b:",
            "#define A ",
            "#define A(b) ",
            "#if a\n",
            "#endif\n",
            "\\\n",
            "// c\n",
            "/* c */",
            "MACRO\n",
            "case a:",
            "enum {",
            "=",
            "?",
            "struct {",
            "- (void)a;\n",
            "}\n",
            ";\n",
        ];
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut found = 0;
        for _ in 0..4000 {
            let mut code = String::new();
            for _ in 0..14 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let word = usize::try_from(seed % 44).ok().and_then(|at| WORDS.get(at));
                code.push_str(word.copied().unwrap_or_default());
                code.push(' ');
            }
            let (is_objc, _) = full(&code);
            found += usize::from(is_objc);
            assert_eq!(is_likely_objc_header(&code, "a.h"), is_objc, "{code}");
        }
        assert!((500..3500).contains(&found), "{found}");
    }
}

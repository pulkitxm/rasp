use std::fmt::Write as _;

use super::{Lexeme, Lexemes, LexerErrorKind, State, StateTransition, parse_trivia};
use crate::arena::Arena;
use crate::syntax::{Keyword, TokenKind, TriviaPiece, escaped};

fn described(lexeme: &Lexeme<'_>) -> String {
    let mut out = String::new();
    if lexeme.is_at_start_of_line {
        out.push('^');
    }
    out.push_str(lexeme.kind.label());
    for text in [lexeme.leading_text(), lexeme.text(), lexeme.trailing_text()] {
        out.push('|');
        escaped(text, &mut out);
    }
    if let Some(error) = lexeme.error {
        let message = match error.kind {
            LexerErrorKind::EditorPlaceholder => "placeholder",
            LexerErrorKind::Other(message) | LexerErrorKind::Warning(message) => message,
        };
        write!(out, "|{}:{message}", error.byte_offset).expect("a string takes any text");
    }
    out
}

fn lexed(source: &str) -> Vec<String> {
    let arena = Arena::new();
    let mut lexemes = Lexemes::new(&arena, source);
    let mut described_lexemes = Vec::new();
    let mut end = 0;
    loop {
        let lexeme = lexemes.advance();
        assert_eq!(lexeme.start, end, "{source:?}");
        end += lexeme.byte_len();
        described_lexemes.push(described(&lexeme));
        if lexeme.kind == TokenKind::EndOfFile {
            assert_eq!(end, source.len(), "{source:?}");
            return described_lexemes;
        }
    }
}

fn assert_lexemes(source: &str, expected: &[&str]) {
    let mut actual = lexed(source);
    if actual.last().is_some_and(|last| last == "endOfFile|||") {
        actual.pop();
    }
    assert_eq!(actual, expected, "{source:?}");
}

#[test]
fn identifiers_and_keywords() {
    assert_lexemes(
        "class Foo _ async `class` `a b` $ $0 $a",
        &[
            "keyword||class| ",
            "identifier||Foo| ",
            "wildcard||_| ",
            "identifier||async| ",
            "identifier||`class`| ",
            "identifier||`a b`| ",
            "dollarIdentifier||$| ",
            "dollarIdentifier||$0| ",
            "identifier||$a|",
        ],
    );
}

#[test]
fn keyword_is_set_for_contextual_keywords_only_without_backticks() {
    let arena = Arena::new();
    let mut lexemes = Lexemes::new(&arena, "async `async` func name");
    let mut next = || {
        let lexeme = lexemes.advance();
        (lexeme.kind, lexeme.keyword)
    };
    assert_eq!(next(), (TokenKind::Identifier, Some(Keyword::Async)));
    assert_eq!(next(), (TokenKind::Identifier, None));
    assert_eq!(next(), (TokenKind::Keyword, Some(Keyword::Func)));
    assert_eq!(next(), (TokenKind::Identifier, None));
}

#[test]
fn every_keyword_is_found_by_its_text() {
    for keyword in Keyword::ALL {
        assert_eq!(Keyword::from_text(keyword.text()), Some(*keyword));
        assert_eq!(Keyword::from_text(&format!("{}x", keyword.text())), None);
    }
    assert_eq!(Keyword::from_text(""), None);
}

#[test]
fn raw_identifiers() {
    assert_lexemes("`$`", &["identifier||`$`|"]);
    assert_lexemes(
        "``",
        &["identifier||``||0:a raw identifier cannot be empty"],
    );
    assert_lexemes(
        "` `",
        &["identifier||` `||0:a raw identifier cannot contain only whitespace characters"],
    );
    assert_lexemes(
        "`+`",
        &["identifier||`+`||0:a raw identifier cannot contain only operator characters"],
    );
    assert_lexemes(
        "`a\\b`",
        &["identifier||`a\\\\b`||2:a raw identifier cannot contain a backslash"],
    );
    assert_lexemes(
        "`a\tb`",
        &["identifier||`a\\tb`||2:invalid whitespace found in raw identifier"],
    );
    assert_lexemes("`a", &["backtick||`|", "identifier||a|"]);
}

#[test]
fn unicode_identifiers() {
    assert_lexemes(
        "À 㗀 🀀 ÿ 俿 a\u{330}",
        &[
            "identifier||À| ",
            "identifier||㗀| ",
            "identifier||🀀| ",
            "identifier||ÿ| ",
            "identifier||俿| ",
            "identifier||a\u{330}|",
        ],
    );
    assert_lexemes(
        "\u{330}",
        &["identifier||\u{330}||0:an identifier cannot begin with this character"],
    );
    assert_lexemes(
        "a “curly string” b",
        &[
            "identifier||a| ",
            "identifier||“curly string”| |0:unicode curly quote found; use '\"' instead",
            "identifier||b|",
        ],
    );
}

#[test]
fn colons() {
    assert_lexemes(
        "a::b : c",
        &[
            "identifier||a|",
            "colonColon||::|",
            "identifier||b| ",
            "colon||:| ",
            "identifier||c|",
        ],
    );
}

#[test]
fn comments() {
    assert_lexemes("/*/ */\na", &["^identifier|/*/ */\\n|a|"]);
    assert_lexemes(
        "/* */\n/**/\n/* /* */ */",
        &["^endOfFile|/* */\\n/**/\\n/* /* */ */||"],
    );
    assert_lexemes(
        "a // b\n// c\nd /* \n */ e",
        &[
            "identifier||a| // b",
            "^identifier|\\n// c\\n|d| /* \\n */ ",
            "^identifier||e|",
        ],
    );
    assert_lexemes(
        "/* /* */",
        &["endOfFile|/* /* */|||0:unterminated '/*' comment"],
    );
    assert_lexemes(
        "a*/",
        &[
            "identifier||a|",
            "unknown||*/||0:unexpected end of block comment",
        ],
    );
    let distant = format!("/*{}*/\u{1}", "x".repeat(70_000));
    assert!(lexed(&distant)[0].contains("offset due to overflow"));
}

#[test]
fn shebang_only_at_the_start_of_the_file() {
    assert_lexemes(
        "#!/usr/bin/swift\nlet",
        &["shebang||#!/usr/bin/swift|", "^keyword|\\n|let|"],
    );
    assert_lexemes(" #!", &["pound| |#|", "exclamationMark||!|"]);
}

#[test]
fn byte_order_mark() {
    assert_lexemes("\u{feff}a", &["identifier|\u{feff}|a|"]);
    assert_lexemes("a\u{feff}b", &["identifier||a\u{feff}b|"]);
    assert_lexemes(
        "+ \u{feff}2",
        &["binaryOperator||+| \u{feff}", "integerLiteral||2|"],
    );
}

#[test]
fn unexpected_characters() {
    assert_lexemes(
        "1\0\nb",
        &[
            "integerLiteral||1|\0|1:nul character embedded in middle of file",
            "^identifier|\\n|b|",
        ],
    );
    assert_lexemes(
        "a \u{a0}\u{a0} b",
        &[
            "identifier||a| \u{a0}\u{a0} |2:non-breaking space (U+00A0) used instead of regular \
             space",
            "identifier||b|",
        ],
    );
    assert_lexemes(
        "func \u{fffd}()",
        &[
            "keyword||func| \u{fffd}|5:invalid character in source file",
            "leftParen||(|",
            "rightParen||)|",
        ],
    );
    assert_lexemes(
        "\u{a0}0xr",
        &[
            "integerLiteral|\u{a0}|0xr||4:'r' is not a valid hexadecimal digit (0-9, A-F) in \
             integer literal",
        ],
    );
}

#[test]
fn conflict_markers() {
    assert_lexemes(
        "<<<<<<< a\nx\n=======\ny\n>>>>>>> b\nz",
        &[
            "^identifier|<<<<<<< a\\nx\\n=======\\ny\\n>>>>>>> b\\n|z||0:source control conflict \
             marker in source file",
        ],
    );
    assert_lexemes(
        ">>>> a\nx\n<<<<\n",
        &["endOfFile|>>>> a\\nx\\n<<<<\\n|||0:source control conflict marker in source file"],
    );
    assert_lexemes(
        "a\n>>>> \n<<<<\n\n/",
        &[
            "identifier||a|",
            "^regexSlash|\\n>>>> \\n<<<<\\n\\n|/||1:source control conflict marker in source \
             file",
            "regexLiteralPattern|||",
        ],
    );
    assert_lexemes(
        "<<<<<<< a >>>>>>> b",
        &[
            "binaryOperator||<<<<<<<| ",
            "identifier||a| ",
            "binaryOperator||>>>>>>>| ",
            "identifier||b|",
        ],
    );
}

#[test]
fn carriage_returns() {
    assert_lexemes(
        "a\r\nb\rc",
        &[
            "identifier||a|",
            "^identifier|\\r\\n|b|",
            "^identifier|\\r|c|",
        ],
    );
    assert_lexemes(
        "\"\"\"\r\na\r\n\"\"\"",
        &[
            "multilineStringQuote||\"\"\"|\\r\\n",
            "^stringSegment||a\\r\\n|",
            "^stringSegment|||",
            "multilineStringQuote||\"\"\"|",
        ],
    );
}

#[test]
fn numbers() {
    let accepted = [
        ("integerLiteral", "1234567890"),
        ("integerLiteral", "1_000"),
        ("integerLiteral", "0b1010101"),
        ("integerLiteral", "0o17_7"),
        ("integerLiteral", "0xfeed_beef"),
        ("floatLiteral", "1.0"),
        ("floatLiteral", "1.0E10"),
        ("floatLiteral", "1e-1_0"),
        ("floatLiteral", "0xff.0p2"),
        ("floatLiteral", "0x1p-3"),
    ];
    for (kind, text) in accepted {
        assert_lexemes(text, &[&format!("{kind}||{text}|")]);
    }
    assert_lexemes(
        "x.1.0",
        &[
            "identifier||x|",
            "period||.|",
            "integerLiteral||1|",
            "period||.|",
            "integerLiteral||0|",
        ],
    );
    assert_lexemes("0.", &["integerLiteral||0|", "period||.|"]);
    assert_lexemes(
        "0xff.fpValue",
        &[
            "integerLiteral||0xff|",
            "period||.|",
            "identifier||fpValue|",
        ],
    );
    assert_lexemes(
        "0.1...0.2",
        &[
            "floatLiteral||0.1|",
            "binaryOperator||...|",
            "floatLiteral||0.2|",
        ],
    );
}

#[test]
fn invalid_numbers() {
    let refused = [
        (
            "0b102",
            4,
            "'2' is not a valid binary digit (0 or 1) in integer literal",
        ),
        (
            "0o18",
            3,
            "'8' is not a valid octal digit (0-7) in integer literal",
        ),
        ("12😡", 2, "'😡' is not a valid digit in integer literal"),
        (
            "0xG",
            2,
            "'G' is not a valid hexadecimal digit (0-9, A-F) in integer literal",
        ),
        (
            "0x",
            2,
            "expected hexadecimal digit (0-9, A-F) in integer literal",
        ),
        (
            "0x1.0",
            5,
            "hexadecimal floating point literal must end with an exponent",
        ),
        (
            "0x1p_",
            4,
            "'_' is not a valid first character in floating point exponent",
        ),
        (
            "1.0e+Q",
            5,
            "'Q' is not a valid digit in floating point exponent",
        ),
        ("1e", 2, "expected a digit in floating point exponent"),
    ];
    for (text, offset, message) in refused {
        let lexemes = lexed(text);
        assert_eq!(lexemes.len(), 2, "{text}");
        assert!(
            lexemes[0].ends_with(&format!("|{text}||{offset}:{message}")),
            "{lexemes:?}"
        );
    }
}

#[test]
fn operators_are_classified_by_what_surrounds_them() {
    assert_lexemes(
        "-a+b - c! &d a.b a ? b : c",
        &[
            "prefixOperator||-|",
            "identifier||a|",
            "binaryOperator||+|",
            "identifier||b| ",
            "binaryOperator||-| ",
            "identifier||c|",
            "exclamationMark||!| ",
            "prefixAmpersand||&|",
            "identifier||d| ",
            "identifier||a|",
            "period||.|",
            "identifier||b| ",
            "identifier||a| ",
            "infixQuestionMark||?| ",
            "identifier||b| ",
            "colon||:| ",
            "identifier||c|",
        ],
    );
    assert_lexemes(
        "a++ /*c*/-b -> (+)",
        &[
            "identifier||a|",
            "postfixOperator||++| /*c*/",
            "prefixOperator||-|",
            "identifier||b| ",
            "arrow||->| ",
            "leftParen||(|",
            "binaryOperator||+|",
            "rightParen||)|",
        ],
    );
    assert_lexemes(
        "a= b",
        &[
            "identifier||a|",
            "equal||=| |0:'=' must have consistent whitespace on both sides",
            "identifier||b|",
        ],
    );
    assert_lexemes("^//", &["binaryOperator||^|//"]);
}

#[test]
fn editor_placeholders() {
    assert_lexemes(
        "!<#b1#> <##>",
        &[
            "prefixOperator||!|",
            "identifier||<#b1#>| |0:placeholder",
            "identifier||<##>||0:placeholder",
        ],
    );
    assert_lexemes("<#", &["prefixOperator||<|", "pound||#|"]);
}

#[test]
fn string_literals() {
    assert_lexemes(
        r#""a\"b" "" "/*""#,
        &[
            r#"stringQuote||"|"#,
            r#"stringSegment||a\\"b|"#,
            r#"stringQuote||"| "#,
            r#"stringQuote||"|"#,
            "stringSegment|||",
            r#"stringQuote||"| "#,
            r#"stringQuote||"|"#,
            "stringSegment||/*|",
            r#"stringQuote||"|"#,
        ],
    );
    assert_lexemes(
        "\"a\n",
        &["stringQuote||\"|", "stringSegment||a|", "^endOfFile|\\n||"],
    );
}

#[test]
fn a_closing_quote_never_starts_a_multi_line_delimiter() {
    assert_lexemes(
        r#""a""""#,
        &[
            r#"stringQuote||"|"#,
            "stringSegment||a|",
            r#"stringQuote||"|"#,
            r#"stringQuote||"|"#,
            "stringSegment|||",
            r#"stringQuote||"|"#,
        ],
    );
}

#[test]
fn invalid_escapes_in_strings() {
    let refused = [
        (
            r"\u",
            r"expected hexadecimal code in \u{...} escape sequence",
        ),
        (r"\u{12", r"expected '}' in \u{...} escape sequence"),
        (
            r"\u{}",
            r"\u{...} escape sequence expects between 1 and 8 hex digits",
        ),
        (r"\u{12341234}", "invalid escape sequence in literal"),
        (r"\q", "invalid escape sequence in literal"),
        ("\0", "nul character embedded in middle of file"),
        ("\u{7}", "unprintable ASCII character found in source file"),
    ];
    for (contents, message) in refused {
        let segment = &lexed(&format!("\"ab{contents}\""))[1];
        assert!(segment.ends_with(&format!("|2:{message}")), "{segment}");
    }
}

#[test]
fn raw_strings() {
    let text = r###"this is a ##"raw"## string"###;
    assert_lexemes(
        &format!("###\"{text}\"###"),
        &[
            "rawStringPoundDelimiter||###|",
            "stringQuote||\"|",
            &format!("stringSegment||{text}|"),
            "stringQuote||\"|",
            "rawStringPoundDelimiter||###|",
        ],
    );
    assert_lexemes(
        r###"#"""# #"\n\#n"#"###,
        &[
            "rawStringPoundDelimiter||#|",
            "stringQuote||\"|",
            "stringSegment||\"|",
            "stringQuote||\"|",
            "rawStringPoundDelimiter||#| ",
            "rawStringPoundDelimiter||#|",
            "stringQuote||\"|",
            r"stringSegment||\\n\\#n|",
            "stringSegment|||",
            "stringQuote||\"|",
            "rawStringPoundDelimiter||#|",
        ],
    );
    assert_lexemes(
        r###"#"\(a)\#(b)"#"###,
        &[
            "rawStringPoundDelimiter||#|",
            "stringQuote||\"|",
            r"stringSegment||\\(a)|",
            r"backslash||\\|",
            "rawStringPoundDelimiter||#|",
            "leftParen||(|",
            "identifier||b|",
            "rightParen||)|",
            "stringSegment|||",
            "stringQuote||\"|",
            "rawStringPoundDelimiter||#|",
        ],
    );
}

#[test]
fn multi_line_strings() {
    assert_lexemes(
        "  \"\"\"\n  a \\\n  b\"\"\n  \"\"\"",
        &[
            "multilineStringQuote|  |\"\"\"|\\n",
            "^stringSegment||  a |\\\\\\n",
            "^stringSegment||  b\"\"\\n|",
            "^stringSegment||  |",
            "multilineStringQuote||\"\"\"|",
        ],
    );
    assert_lexemes(
        "#\"\"\"\na\\\n\\#  \nb\n\"\"\"#",
        &[
            "rawStringPoundDelimiter||#|",
            "multilineStringQuote||\"\"\"|\\n",
            "^stringSegment||a\\\\\\n|",
            "^stringSegment|||\\\\#  \\n",
            "^stringSegment||b\\n|",
            "^stringSegment|||",
            "multilineStringQuote||\"\"\"|",
            "rawStringPoundDelimiter||#|",
        ],
    );
}

#[test]
fn nested_interpolations() {
    assert_lexemes(
        r#""a\(f("b\(c)", (d)) )e""#,
        &[
            "stringQuote||\"|",
            "stringSegment||a|",
            r"backslash||\\|",
            "leftParen||(|",
            "identifier||f|",
            "leftParen||(|",
            "stringQuote||\"|",
            "stringSegment||b|",
            r"backslash||\\|",
            "leftParen||(|",
            "identifier||c|",
            "rightParen||)|",
            "stringSegment|||",
            "stringQuote||\"|",
            "comma||,| ",
            "leftParen||(|",
            "identifier||d|",
            "rightParen||)|",
            "rightParen||)| ",
            "rightParen||)|",
            "stringSegment||e|",
            "stringQuote||\"|",
        ],
    );
}

#[test]
fn a_newline_ends_the_interpolation_of_a_single_line_string() {
    assert_lexemes(
        "\"\\(a\nb",
        &[
            "stringQuote||\"|",
            "stringSegment|||",
            r"backslash||\\|",
            "leftParen||(|",
            "identifier||a|",
            "stringSegment|||",
            "^identifier|\\n|b|",
        ],
    );
    assert_lexemes(
        "\"\"\"\n\\(a\n)\n\"\"\"",
        &[
            "multilineStringQuote||\"\"\"|\\n",
            "^stringSegment|||",
            r"backslash||\\|",
            "leftParen||(|",
            "identifier||a|",
            "^rightParen|\\n|)|",
            "stringSegment||\\n|",
            "^stringSegment|||",
            "multilineStringQuote||\"\"\"|",
        ],
    );
}

#[test]
fn regex_literals() {
    assert_lexemes(
        "/a(b)[(]/ ##/a/#b/##",
        &[
            "regexSlash||/|",
            "regexLiteralPattern||a(b)[(]|",
            "regexSlash||/| ",
            "regexPoundDelimiter||##|",
            "regexSlash||/|",
            "regexLiteralPattern||a/#b|",
            "regexSlash||/|",
            "regexPoundDelimiter||##|",
        ],
    );
    assert_lexemes(
        "#/\na\n  /#",
        &[
            "regexPoundDelimiter||#|",
            "regexSlash||/|",
            "regexLiteralPattern||\\na\\n  |",
            "regexSlash||/|",
            "regexPoundDelimiter||#|",
        ],
    );
    assert_lexemes(
        "!^/a/ x",
        &[
            "prefixOperator||!^|",
            "regexSlash||/|",
            "regexLiteralPattern||a|",
            "regexSlash||/| ",
            "identifier||x|",
        ],
    );
}

#[test]
fn slashes_that_do_not_start_a_regex_literal() {
    assert_lexemes(
        "min(a / 2, b / 2)",
        &[
            "identifier||min|",
            "leftParen||(|",
            "identifier||a| ",
            "binaryOperator||/| ",
            "integerLiteral||2|",
            "comma||,| ",
            "identifier||b| ",
            "binaryOperator||/| ",
            "integerLiteral||2|",
            "rightParen||)|",
        ],
    );
    assert_lexemes(
        "func /^/ (",
        &["keyword||func| ", "binaryOperator||/^/| ", "leftParen||(|"],
    );
    assert_lexemes(
        "a /==/ b",
        &[
            "identifier||a| ",
            "binaryOperator||/==/| ",
            "identifier||b|",
        ],
    );
}

#[test]
fn a_regex_literal_may_follow_an_optional_try() {
    assert_lexemes(
        "try? /^ x/",
        &[
            "keyword||try|",
            "postfixQuestionMark||?| ",
            "regexSlash||/|",
            "regexLiteralPattern||^ x|",
            "regexSlash||/|",
        ],
    );
    assert_lexemes(
        "a? /^ x/",
        &[
            "identifier||a|",
            "postfixQuestionMark||?| ",
            "binaryOperator||/^| ",
            "identifier||x|",
            "postfixOperator||/|",
        ],
    );
}

#[test]
fn unterminated_and_invalid_regex_literals() {
    assert_lexemes(
        "#/\nabc",
        &[
            "regexPoundDelimiter||#|",
            "regexSlash||/|",
            "regexLiteralPattern|||",
            "^identifier|\\n|abc|",
        ],
    );
    assert_lexemes(
        "##/a/#",
        &[
            "regexPoundDelimiter||##|",
            "regexSlash||/|",
            "regexLiteralPattern||a|",
            "regexSlash||/|",
            "regexPoundDelimiter||#|",
        ],
    );
    assert_lexemes(
        "#/\na /#",
        &[
            "regexPoundDelimiter||#|",
            "regexSlash||/|",
            "regexLiteralPattern||\\na ||3:multi-line regex closing delimiter must appear on new \
             line",
            "regexSlash||/|",
            "regexPoundDelimiter||#|",
        ],
    );
}

#[test]
fn a_transition_lexes_the_current_lexeme_again() {
    let arena = Arena::new();
    let mut lexemes = Lexemes::new(&arena, r#""\(a "b""#);
    let mut current = lexemes.advance();
    for _ in 0..5 {
        current = lexemes.advance();
    }
    assert_eq!(described(&current), "stringQuote||\"|");
    assert!(matches!(
        current.cursor.current_state(),
        State::InStringInterpolation { paren_count: 0, .. }
    ));
    let before = current.cursor;
    lexemes.perform(StateTransition::Pop, &mut current);
    assert!(before.has_progressed(&current.cursor));
    assert_eq!(current.start, before.position);
    assert_eq!(described(&current), "stringSegment|||");
    assert_eq!(described(&lexemes.advance()), "stringQuote||\"|");
}

#[test]
fn advancing_by_an_offset_splits_the_current_lexeme() {
    let arena = Arena::new();
    let mut lexemes = Lexemes::new(&arena, "a\n>>= b");
    lexemes.advance();
    let mut current = lexemes.advance();
    let before = current.cursor;
    assert_eq!(described(&current), "^binaryOperator|\\n|>>=| ");
    lexemes.advance_by(2, &mut current);
    assert_eq!(described(&current), "postfixOperator||>=| ");
    assert!(current.cursor.has_progressed(&before));
    assert_eq!(described(lexemes.peek()), "identifier||b|");
}

#[test]
fn trivia_pieces() {
    use TriviaPiece::{
        Backslashes, BlockComment, CarriageReturnLineFeeds, CarriageReturns, DocBlockComment,
        DocLineComment, Formfeeds, LineComment, Newlines, Pounds, Spaces, Tabs, UnexpectedText,
        VerticalTabs,
    };
    let arena = Arena::new();
    let assert_pieces = |text, expected: &[TriviaPiece<'_>]| {
        assert_eq!(parse_trivia(&arena, text, true), expected, "{text:?}");
    };
    assert_pieces("", &[]);
    assert_pieces(" ", &[Spaces(1)]);
    assert_pieces("\n\n    ", &[Newlines(2), Spaces(4)]);
    assert_pieces("\t\t\u{b}\u{c}", &[Tabs(2), VerticalTabs(1), Formfeeds(1)]);
    assert_pieces(
        "\r\n\r\r\n\r\n\n",
        &[
            CarriageReturnLineFeeds(1),
            CarriageReturns(1),
            CarriageReturnLineFeeds(2),
            Newlines(1),
        ],
    );
    assert_pieces(
        "/* */\n/**/\n/** /* */ */",
        &[
            BlockComment("/* */"),
            Newlines(1),
            BlockComment("/**/"),
            Newlines(1),
            DocBlockComment("/** /* */ */"),
        ],
    );
    assert_pieces(
        "\u{feff}/// a\n// b",
        &[
            UnexpectedText("\u{feff}"),
            DocLineComment("/// a"),
            Newlines(1),
            LineComment("// b"),
        ],
    );
    assert_pieces(
        "#!/bin/env swift",
        &[
            Pounds(1),
            UnexpectedText("!/bin/env"),
            Spaces(1),
            UnexpectedText("swift"),
        ],
    );
    assert_pieces("\\##\n", &[Backslashes(1), Pounds(2), Newlines(1)]);
    assert_pieces(
        "<<<<<<< a\n>>>>>>> b\n",
        &[UnexpectedText("<<<<<<< a\n>>>>>>> b"), Newlines(1)],
    );
}

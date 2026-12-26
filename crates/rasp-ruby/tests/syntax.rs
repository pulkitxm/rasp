#[path = "../examples/dump/print.rs"]
mod print;

use rasp_ruby::parse::parse;
use rasp_ruby::source::Source;

fn unescape(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'\\' => match rest.next() {
                Some(b'n') => b'\n',
                Some(b'x') => {
                    let digits: String = rest.by_ref().take(2).map(char::from).collect();
                    u8::from_str_radix(&digits, 16).unwrap()
                }
                other => other.unwrap(),
            },
            _ => byte,
        });
    }
    bytes
}

#[test]
fn trees_and_tokens_match_rubocop_for_each_version() {
    let mut failures = Vec::new();
    let mut count = 0;
    for case in include_str!("syntax.txt").split("\n@@ ") {
        let mut parts = case.split("\n== ");
        let source = parts.next().unwrap().trim_start_matches("@@ ");
        for part in parts {
            let (versions, expected) = part.trim_end().split_once('\n').unwrap();
            for version in versions.split(' ') {
                count += 1;
                let actual = print::print("a.rb", unescape(source), version.parse().unwrap());
                let matches = if expected == "invalid" {
                    actual.starts_with("INVALID")
                } else {
                    actual.trim_end() == expected
                };
                if !matches {
                    failures.push(format!("{version} {source}\n{expected}\n{actual}"));
                }
            }
        }
    }
    assert!(count > 8000);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const ERRORS: &[(&str, u32, u32, &str)] = &[
    ("def f a, ...\nend", 9, 12, "unexpected token tBDOT3"),
    ("f(a:, b)", 4, 5, "unexpected token tCOMMA"),
    ("puts(1 2)", 7, 8, "unexpected token tINTEGER"),
    ("def f(&) = 1", 7, 8, "unexpected token tRPAREN"),
    ("a.b(", 3, 4, "unexpected token $end"),
    ("\"abc", 0, 1, "unterminated string meets end of file"),
    ("x = \"a#{b", 8, 9, "unexpected token $end"),
    ("<<A\nb", 0, 1, "unterminated string meets end of file"),
    ("08", 1, 2, "invalid octal digit"),
    ("$%1", 0, 1, "unexpected `$'"),
    (
        "/(?<a>b/",
        0,
        8,
        "end pattern with unmatched parenthesis: /(?<a>b/",
    ),
    ("/[z-a]/x", 0, 7, "empty range in char class: /[z-a]/x"),
    ("x = b:foo", 4, 6, "unexpected token tLABEL"),
    (
        "class a; end",
        6,
        7,
        "class or module name must be a constant literal",
    ),
    ("def f(a, a); end", 9, 10, "duplicate argument name"),
    ("self = 1", 0, 4, "cannot assign to a keyword"),
    (
        "alias $a $1",
        9,
        11,
        "cannot define an alias for a back-reference variable",
    ),
];

#[test]
fn errors_match_rubocop() {
    for &(text, begin, end, message) in ERRORS {
        let source = Source::new("a.rb", text.to_owned());
        let error = parse(&source, 27).errors.swap_remove(0);
        assert_eq!(
            (error.begin, error.end, error.message.as_str()),
            (begin, end, message),
            "{text}"
        );
    }
}

const FIRST_ERRORS_SINCE_33: &[(&str, u32, u32, &str)] = &[
    (
        "x = [1\ny = 2 3",
        7,
        8,
        "unexpected local variable or method; expected a `,` separator for the array elements",
    ),
    (
        "foo do\n  bar(1 2)\nend",
        15,
        16,
        "unexpected integer; expected a `)` to close the arguments",
    ),
    (
        "class A::b; end",
        9,
        10,
        "class or module name must be a constant literal",
    ),
    (
        "class 1; end",
        6,
        7,
        "class or module name must be a constant literal",
    ),
    (
        "class A\n  def b\n  end",
        0,
        5,
        "expected an `end` to close the `class` statement",
    ),
    (
        "a.b(1,\n  c d: 1",
        11,
        13,
        "unexpected label; expected a `)` to close the arguments",
    ),
    (
        "x. = 1",
        3,
        4,
        "unexpected '='; expecting a message to send to the receiver",
    ),
    (
        "x = Foo:: .a",
        9,
        10,
        "expected a constant after the `::` operator",
    ),
    ("x = = 1", 2, 3, "expected an expression after `=`"),
    (
        "class A < < B\nend",
        8,
        9,
        "expected a superclass after `<`",
    ),
    ("a, , b", 0, 2, "unexpected write target"),
    ("foo 1, : b", 5, 6, "unexpected ':'; expected an argument"),
    (
        "[1, , 2]",
        2,
        3,
        "expected an expression for the array element",
    ),
    (
        "def f(a b)\nend",
        8,
        9,
        "unexpected local variable or method; expected a `)` to close the parameters",
    ),
    (
        "def f(a =)\nend",
        8,
        9,
        "expected a default value for the parameter",
    ),
    (
        "[1 2]",
        2,
        3,
        "unexpected integer; expected a `,` separator for the array elements",
    ),
    ("a[1 b]", 3, 4, "expected a matching `]`"),
    (
        "x = {a: 1 2}",
        4,
        5,
        "expected a `}` to close the hash literal",
    ),
    ("1 = 2", 2, 3, "unexpected '='; target cannot be written"),
    (
        "@ = 1",
        0,
        1,
        "'@' without identifiers is not allowed as an instance variable name",
    ),
    (
        "$ = 1",
        0,
        1,
        "'$' without identifiers is not allowed as a global variable name",
    ),
    (
        "x = /a",
        4,
        5,
        "unterminated regexp meets end of file; expected a closing delimiter",
    ),
    (
        "foo(1",
        4,
        5,
        "unexpected end-of-input; expected a `)` to close the arguments",
    ),
    ("[1,", 2, 3, "expected an expression for the array element"),
    (
        "x.\n",
        2,
        3,
        "unexpected end-of-input; expecting a message to send to the receiver",
    ),
    ("x =\n", 2, 3, "expected an expression after `=`"),
    ("x::", 2, 3, "expected a constant after the `::` operator"),
    ("end", 0, 3, "unexpected token end"),
    (
        "foo do\n  if a\n  end",
        4,
        6,
        "expected a block beginning with `do` to end with `end`",
    ),
    (
        "foo {\n  a = {b: 1\n}",
        4,
        5,
        "expected a block beginning with `{` to end with `}`",
    ),
    (
        "while a\n  b",
        0,
        5,
        "expected an `end` to close the `while` statement",
    ),
    (
        "-> do\n  1",
        0,
        2,
        "expected a lambda block beginning with `do` to end with `end`",
    ),
    (
        "-> {\n  1",
        3,
        4,
        "expected a lambda block beginning with `{` to end with `}`",
    ),
    (
        "x = ->(a) {\n  1",
        10,
        11,
        "expected a lambda block beginning with `{` to end with `}`",
    ),
    (
        "x = ->(a) do\n  1",
        4,
        6,
        "expected a lambda block beginning with `do` to end with `end`",
    ),
    (
        "module end\nend",
        0,
        6,
        "class or module name must be a constant literal",
    ),
    (
        "class A < B\n  def a\n    [1,\n     2 3]\n  end\nend",
        34,
        35,
        "unexpected integer; expected a `,` separator for the array elements",
    ),
    (
        "x = [\n  1\ny = 2",
        10,
        11,
        "unexpected local variable or method; expected a `,` separator for the array elements",
    ),
    (
        "x = {\n  a: 1\n",
        4,
        5,
        "expected a `}` to close the hash literal",
    ),
    (
        "foo(a do\n  b 1 2\nend)",
        15,
        16,
        "unexpected integer, expecting end-of-input",
    ),
    (
        "def a = 1\nfoo(1 2)",
        16,
        17,
        "unexpected integer; expected a `)` to close the arguments",
    ),
    (
        "def self.a(b) = 1\nx.y 1 2",
        24,
        25,
        "unexpected integer, expecting end-of-input",
    ),
    (
        "if a\n  b\nelse c 1 'a'\nend",
        18,
        19,
        "unexpected string literal, expecting end-of-input",
    ),
    ("x = 'a", 4, 5, "unterminated string meets end of file"),
    (
        "x = é, é.",
        8,
        9,
        "unexpected end-of-input; expecting a message to send to the receiver",
    ),
    (
        "foo { next &a }",
        11,
        12,
        "unexpected '&', expecting end-of-input",
    ),
    (
        "def a(&b)\n  return &b\nend",
        19,
        20,
        "unexpected '&', expecting end-of-input",
    ),
    (
        "def ({}).foo\nend",
        5,
        7,
        "cannot define a singleton method for a literal",
    ),
];

#[test]
fn what_ruby_33_accepts_stays_accepted() {
    for text in ["foo { next 1, &a }", "foo(&a)", "def (a).b\nend"] {
        for version in [33, 34, 40] {
            let source = Source::new("a.rb", text.to_owned());
            let errors = parse(&source, version).errors;
            assert!(errors.is_empty(), "{version} {text}");
        }
    }
}

#[test]
fn first_errors_match_rubocop_since_ruby_33() {
    for &(text, begin, end, message) in FIRST_ERRORS_SINCE_33 {
        for version in [33, 34, 40] {
            let source = Source::new("a.rb", text.to_owned());
            let errors = parse(&source, version).errors;
            let first = errors.iter().min_by_key(|error| (error.begin, error.end));
            let first = first.unwrap();
            assert_eq!(
                (first.begin, first.end, first.message.as_str()),
                (begin, end, message),
                "{version} {text}"
            );
        }
    }
}

#[test]
fn error_lists_match_rubocop_for_each_version() {
    let mut count = 0;
    for case in include_str!("errors.txt").split("@@ ").skip(1) {
        let mut parts = case.split("\n== ");
        let text = String::from_utf8(unescape(parts.next().unwrap())).unwrap();
        for part in parts {
            let (versions, expected) = part.split_once('\n').unwrap();
            for version in versions.split(' ') {
                count += 1;
                let source = Source::new("a.rb", text.clone());
                let mut actual = String::new();
                for error in parse(&source, version.parse().unwrap()).errors {
                    let message = error.message.replace('\\', "\\\\").replace('\n', "\\n");
                    actual += &format!("{} {} {message}\n", error.begin, error.end);
                }
                assert_eq!(actual.trim_end(), expected.trim_end(), "{version} {text}");
            }
        }
    }
    assert!(count >= 90);
}

#[test]
fn every_construct_of_a_newer_ruby_is_listed_in_a_long_file() {
    let methods = "  def a = foo(1, b: 2)\n".repeat(3000);
    let source = Source::new("a.rb", format!("class A\n{methods}end\n"));
    let errors = parse(&source, 27).errors;
    assert_eq!(errors.len(), 3001);
    for (index, error) in (0..).zip(&errors[..3000]) {
        let begin = 16 + 23 * index;
        assert_eq!(
            (error.begin, error.end, error.message.as_str()),
            (begin, begin + 1, "unexpected token tEQL")
        );
    }
}

#[test]
fn a_name_in_a_binary_file_is_a_constant_only_with_an_ascii_capital() {
    for version in [27, 31, 34] {
        for (name, kind) in [("\u{e9}t\u{e9}", "lvasgn"), ("A\u{e9}", "casgn")] {
            let text = format!("# encoding: binary\n{name} = 1\n");
            let source = Source::decode("a.rb", text.into_bytes()).unwrap();
            let parsed = parse(&source, version);
            let root = parsed.tree.root().unwrap();
            assert_eq!(root.kind().name(), kind, "{version} {name}");
        }
    }
}

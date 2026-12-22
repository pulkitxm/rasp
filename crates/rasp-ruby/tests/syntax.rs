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

use std::time::Duration;

use rasp_dart::{Error, Options, Version, parse};
use rasp_write::watched_time;

mod tree;

const NEWEST: Version = Version::new(3, 14);

fn read(source: &str, language_version: Version) -> Result<Option<String>, Error> {
    let options = Options {
        language_version,
        ..Options::default()
    };
    parse(source, &options).map(|ast| tree::problem(&ast))
}

#[track_caller]
fn accepts(language_version: Version, sources: &[&str]) {
    for source in sources {
        assert_eq!(read(source, language_version), Ok(None), "{source}");
    }
}

#[track_caller]
fn rejects(language_version: Version, sources: &[&str]) {
    for source in sources {
        assert!(
            matches!(read(source, language_version), Err(Error::Syntax { .. })),
            "{source}"
        );
    }
}

#[track_caller]
fn leaves(language_version: Version, sources: &[&str]) {
    for source in sources {
        assert!(
            matches!(
                read(source, language_version),
                Err(Error::Unsupported { .. })
            ),
            "{source}"
        );
    }
}

#[test]
fn type_arguments_and_comparisons() {
    accepts(
        NEWEST,
        &[
            "f() { a<b>(c); }",
            "f() { a<b>.c(); }",
            "f() { a<b>.new(); }",
            "f() { a<static>.b(); }",
            "f() { x(a<b, c>(d)); }",
            "f() { x(a<b, c>d); }",
            "f() { a<b<c<d>>>(e); }",
            "f() { x = a < b; y = c > d; }",
            "f() { x = a >> b >>> c << d; }",
            "f() { x = a >= b; x >>>= c; }",
            "List<List<List<int>>> a = <List<List<int>>>[];",
            "a.void b;",
        ],
    );
    rejects(
        NEWEST,
        &[
            "f() { x = a < b < c; }",
            "f() { x = a == b == c; }",
            "f() { x &&= a; }",
            "f() { x(a<b>c); }",
        ],
    );
}

#[test]
fn conditionals_and_null_aware_operators() {
    accepts(
        NEWEST,
        &[
            "f() { x = a ? [b] : c; }",
            "f() { x = a?[b]; }",
            "f() { x = a?[b] ? c : d; }",
            "f() { x = {a ? [b] : c}; }",
            "f() { x = a is b? ? c : d; }",
            "f() { x = a ? (b) : c; }",
            "f() { x = [?a, ?a?.b]; }",
        ],
    );
}

#[test]
fn string_escapes() {
    accepts(
        NEWEST,
        &[
            r"var a = '\x41\u0041\u{41}\u{10FFFF}\q';",
            r"var a = r'\x\u';",
            r"var a = '\\x';",
        ],
    );
    rejects(
        NEWEST,
        &[
            r"var a = '\x4';",
            r"var a = '\u004';",
            r"var a = '\u{}';",
            r"var a = '\u{0041';",
            r"var a = '\u{110000}';",
            r"var a = '\x4$b';",
        ],
    );
}

#[test]
fn super_needs_a_selector_only_where_the_official_parser_checks() {
    accepts(
        NEWEST,
        &[
            "f() { return super; }",
            "f() { x = (super, 1); }",
            "f() { x = super + 1; }",
        ],
    );
    rejects(
        NEWEST,
        &[
            "f() { x = super; }",
            "f() { x = 1 + super; }",
            "f() { g(super); }",
        ],
    );
}

#[test]
fn features_follow_the_language_version() {
    let patterns = "f() { if (a case var b) {} }";
    accepts(Version::new(3, 0), &[patterns]);
    rejects(Version::new(2, 19), &[patterns]);
    let tearoff = "var a = b<c>;";
    accepts(Version::new(2, 15), &[tearoff]);
    rejects(Version::new(2, 14), &[tearoff]);
    accepts(Version::new(2, 14), &["var a = b<c>.d();"]);
    let shorthand = "A a = .b;";
    accepts(Version::new(3, 10), &[shorthand]);
    rejects(Version::new(3, 9), &[shorthand]);
}

#[test]
fn a_version_comment_wins_over_the_options() {
    rejects(NEWEST, &["// @dart = 2.19\nf() { if (a case var b) {} }"]);
    accepts(
        Version::new(2, 19),
        &["// @dart = 3.0\nf() { if (a case var b) {} }"],
    );
}

#[test]
fn code_that_would_lose_text_is_left_alone() {
    leaves(
        NEWEST,
        &[
            "class A { covariant set a(b) {} }",
            "class A { a() native 'x' {} }",
        ],
    );
    leaves(
        Version::new(2, 19),
        &["f() { switch (a) { case b when c: } }"],
    );
}

fn nested(open: &str, middle: &str, close: &str, times: usize) -> String {
    format!(
        "f() async {{ {}{middle}{}; }}",
        open.repeat(times),
        close.repeat(times)
    )
}

const SHAPES: [(&str, &str, &str); 14] = [
    ("(", "1", ")"),
    ("[", "1", "]"),
    ("a(", "1", ")"),
    ("a[", "1", "]"),
    ("!", "a", ""),
    ("await ", "a", ""),
    ("() => ", "a", ""),
    ("a = ", "a", ""),
    ("a ? b : ", "c", ""),
    ("'${", "1", "}'"),
    ("{", "", "}"),
    ("if (a) ", "b", ""),
    ("a<", "b", "> c"),
    ("(", "int", ",) c"),
];

fn with_large_stack(check: fn()) {
    let outcome = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(check)
        .map(std::thread::JoinHandle::join);
    assert!(matches!(outcome, Ok(Ok(()))));
}

#[test]
fn deep_code_is_parsed_or_left_alone() {
    with_large_stack(|| {
        for (open, middle, close) in &SHAPES[..12] {
            accepts(NEWEST, &[&nested(open, middle, close, 200)]);
        }
        accepts(
            NEWEST,
            &[&format!("{}int{} a;", "A<".repeat(200), ">".repeat(200))],
        );
        for (open, middle, close) in SHAPES {
            let source = nested(open, middle, close, 50_000);
            assert!(read(&source, NEWEST).is_err(), "{open}");
        }
        leaves(NEWEST, &[&nested("a + ", "b", "", 50_000)]);
        leaves(NEWEST, &[&nested("", "a", ".b()", 50_000)]);
    });
}

#[test]
fn the_deepest_code_is_formatted_or_left_alone() {
    std::thread::scope(|scope| {
        for (open, middle, close) in &SHAPES[..12] {
            _ = scope.spawn(move || {
                for version in [NEWEST, Version::LATEST_SHORT_STYLE] {
                    let run = |times, limit: Option<Duration>| {
                        let options = Options {
                            language_version: version,
                            deadline: limit.map(|limit| watched_time() + limit),
                            ..Options::default()
                        };
                        rasp_dart::format(&nested(open, middle, close, times), &options)
                    };
                    let shallow = run(10, None);
                    assert!(shallow.is_ok(), "{open} in {version:?}: {shallow:?}");
                    let deep = run(3990, Some(Duration::from_millis(500)));
                    assert!(
                        !matches!(deep, Err(Error::Unexpected(_) | Error::Syntax { .. })),
                        "{open} in {version:?}: {deep:?}"
                    );
                }
            });
        }
    });
}

#[test]
fn code_is_not_moved_into_a_comment() {
    let source = "f() {\n  (int value, // comment\n  String label) x;\n}\n";
    let options = Options {
        language_version: Version::new(3, 6),
        ..Options::default()
    };
    let error = rasp_dart::format(source, &options).unwrap_err().to_string();
    assert!(
        error.starts_with("the formatted code would be broken"),
        "{error}"
    );
}

#[test]
fn a_comparison_before_a_dot_shorthand_is_not_a_type() {
    accepts(
        NEWEST,
        &[
            "var x = [a < b, .c()];",
            "var x = (a < b, .c(1));",
            "f() { g(a < b, .c(1), .d(2)); }",
            "var x = Row(children: [a < b, .center()]);",
        ],
    );
}

#[test]
fn members_of_dot_shorthands_can_be_assigned_inside_an_expression() {
    accepts(
        NEWEST,
        &[
            "var x = .a.b = 1;",
            "var x = .a()[0] = 1;",
            "var x = .a[0] += 1;",
            "var x = .a?.b = 1;",
            "var x = const .a().b = 1;",
            "f() { g(.a.b = 1); }",
            "f() { for (.a.b = 1; ; .a.b = 2) c; }",
        ],
    );
    rejects(
        NEWEST,
        &[
            "var x = .a = 1;",
            "var x = .a() = 1;",
            "var x = .a().b() = 1;",
            "f() { .a.b = 1; }",
            "f() { .a()[0] = 1; }",
        ],
    );
}

#[test]
fn long_flat_code_is_not_deep() {
    with_large_stack(|| {
        accepts(
            NEWEST,
            &[
                &format!("var x = [{}];", "a < b, ".repeat(2_000)),
                &format!("var x = {}c;", "a == 0 ? b : ".repeat(600)),
            ],
        );
    });
}

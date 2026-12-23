use rasp_java::lexer::lex;
use rasp_java::parser::parse;
use rasp_java::{Options, format};
use std::time::{Duration, Instant};

fn outcome(source: &str) -> Result<usize, String> {
    let lexed = lex(source).map_err(|error| error.message)?;
    parse(source, &lexed)
        .map(|(ast, _)| ast.len())
        .map_err(|error| error.message)
}

fn field(value: &str) -> String {
    format!("class A {{ Object x = {value}; }}")
}

fn method(body: &str) -> String {
    format!("class A {{ void f() {{ {body} }} }}")
}

fn nested(open: &str, middle: &str, close: &str, depth: usize) -> String {
    format!("{}{middle}{}", open.repeat(depth), close.repeat(depth))
}

fn shapes(depth: usize) -> Vec<String> {
    let expressions = [
        ("(", "a", ")"),
        ("f(", "a", ")"),
        ("a[", "b", "]"),
        ("-", "a", ""),
        ("!", "a", ""),
        ("(int) ", "a", ""),
        ("(A) ", "a", ""),
        ("a -> ", "b", ""),
        ("(a) -> ", "b", ""),
        ("() -> { return ", "b", "; }"),
        ("a ? ", "b", " : c"),
        ("a = ", "b", ""),
        ("new A(", "b", ")"),
        ("new A() { Object x = ", "b", "; }"),
        ("new int[", "1", "]"),
        ("new Object[] {", "1", "}"),
        ("switch (a) { default -> ", "b", "; }"),
        ("switch (", "a", ") { default -> b; }"),
        ("a + (", "b", ")"),
    ];
    let statements = [
        ("{ ", "", " }"),
        ("if (a) ", ";", ""),
        ("if (a) b(); else ", ";", ""),
        ("while (a) ", ";", ""),
        ("for (;;) ", ";", ""),
        ("do ", ";", " while (a);"),
        ("a: ", ";", ""),
        ("try { ", "", " } finally { }"),
        ("synchronized (a) { ", "", " }"),
        ("switch (a) { case 1: ", "", " }"),
        ("switch (a) { case 1 -> { ", "", " } }"),
        ("class B { void f() { ", "", " } }"),
    ];
    let mut sources: Vec<String> = expressions
        .iter()
        .map(|(open, middle, close)| field(&nested(open, middle, close, depth)))
        .collect();
    sources.extend(
        statements
            .iter()
            .map(|(open, middle, close)| method(&nested(open, middle, close, depth))),
    );
    let pattern = nested("A(", "B b", ")", depth);
    sources.push(field(&format!("a instanceof {pattern}")));
    sources.push(method(&format!("switch (a) {{ case {pattern} -> b(); }}")));
    let annotation = nested("@A(", "1", ")", depth);
    sources.push(field(&format!("{annotation} B::c")));
    sources.push(field(&format!("({annotation} B) c")));
    let generic = nested("A<", "B", ">", depth);
    sources.push(field(&format!("new {generic}()")));
    sources.push(field(&format!("({generic}) a")));
    sources.push(field(&format!("a.<{generic}>b()")));
    sources.push(method(&format!("{generic} a;")));
    sources.push(nested("class A { ", "", " }", depth));
    sources.push(format!("{} class A {{ }}", nested("@A(", "1", ")", depth)));
    sources.push(format!(
        "{} class A {{ }}",
        nested("@A({", "1", "})", depth)
    ));
    sources
}

fn chains(length: usize) -> Vec<String> {
    let repeated = |text: &str| text.repeat(length);
    vec![
        field(&format!("a{}", repeated(" + a"))),
        field(&format!("a{}", repeated(" && a == b"))),
        field(&format!("a{}", repeated(" < a"))),
        field(&format!("a{}", repeated(".a < b"))),
        field(&format!("f(a{})", repeated(" < a, a"))),
        field(&format!("a{}", repeated(".b()"))),
        field(&format!("a{}", repeated(".b"))),
        field(&format!("a{}", repeated("[0]"))),
        field(&format!("{}c", repeated("a ? b : "))),
        field(&format!("{{ {} }}", repeated("a, "))),
        method(&format!("{};", repeated("if (a) b(); else "))),
        method(&repeated("a();")),
        format!("class A {{ int{} x; }}", repeated("[]")),
        format!("class A {{ a{} x; }}", repeated(".a")),
        format!("package a{};", repeated(".a")),
        repeated("class A { }"),
        repeated(";"),
    ]
}

#[test]
fn accepts_ordinary_nesting() {
    for source in shapes(60) {
        assert!(outcome(&source).is_ok(), "{:?}: {source}", outcome(&source));
    }
}

#[test]
fn refuses_extreme_nesting_without_overflowing() {
    for depth in [350, 1_000, 20_000] {
        for source in shapes(depth) {
            let result = outcome(&source);
            if depth > 1_000 && !source.contains("else") {
                assert_eq!(
                    result.err().as_deref(),
                    Some("the code is nested too deeply"),
                    "{}",
                    &source[..80]
                );
            }
        }
    }
}

#[test]
fn accepts_long_chains() {
    for source in chains(50_000) {
        let start = &source[..source.len().min(80)];
        assert!(
            outcome(&source).is_ok(),
            "{start}: {:?}",
            outcome(&source).err()
        );
    }
}

#[test]
fn survives_unclosed_nesting() {
    for source in shapes(3_000) {
        for part in [source.len() / 4, source.len() / 2, source.len() - 1] {
            assert!(outcome(&source[..part]).is_err());
        }
    }
}

fn formatted(source: String) -> Result<String, String> {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || format(&source, &Options::default()).map_err(|error| error.message))
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn formats_long_chains_and_lists() {
    let calls = ".a()".repeat(30_000);
    let fields = ".a".repeat(30_000);
    let annotations = "@B ".repeat(30_000);
    let strings = format!("\"{}\"", "m".repeat(110));
    let strings = vec![strings; 1_500].join(" + ");
    let started = Instant::now();
    for source in [
        method(&format!("x{calls};")),
        method(&format!("x{fields}.b();")),
        format!("class A {{ {annotations}void f() {{}} }}"),
        method(&format!("String s = {strings};")),
    ] {
        let start = source[..60].to_owned();
        let result = formatted(source);
        assert!(result.is_ok(), "{start}: {:?}", result.err());
    }
    let spent = started.elapsed();
    assert!(spent < Duration::from_secs(90), "{spent:?}");
}

#[test]
fn refuses_a_staircase_that_would_fill_the_memory() {
    let chain = |length| field(&format!("{}c", "a ? b : ".repeat(length)));
    assert!(formatted(chain(100)).is_ok());
    for length in [300, 3_000] {
        assert_eq!(
            formatted(chain(length)),
            Err("the formatted code would be indented more than 1000 columns".to_owned())
        );
    }
}

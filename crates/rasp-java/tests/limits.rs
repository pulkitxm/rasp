use rasp_java::lexer::lex;
use rasp_java::parser::parse;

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
fn refuses_long_chains_of_operators_that_no_code_repeats() {
    for (start, middle, end) in [
        ("class A { boolean x = a", " instanceof B", "; }"),
        ("class A { B x = a", "::b", "; }"),
        ("class A { int x = a", "++ --", "; }"),
        ("class A { A<B>", ".C<B>", " x; }"),
    ] {
        let source = |length: usize| format!("{start}{}{end}", middle.repeat(length));
        let refused = |length: usize| {
            outcome(&source(length)).is_err_and(|error| error == "the code is nested too deeply")
        };
        assert!(!refused(150), "{middle}");
        assert!(refused(50_000), "{middle}");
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

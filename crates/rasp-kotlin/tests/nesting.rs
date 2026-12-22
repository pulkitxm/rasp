use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use rasp_kotlin::{Config, format, lint};

const DEPTH: usize = 21_000;
const ALLOWED_DEPTH: usize = 19_000;
const ALLOWED_NESTING: usize = 900;
const WIDTH: usize = 500;

fn nested_at(depth: usize, open: &str, middle: &str, close: &str) -> String {
    format!("{}{middle}{}", open.repeat(depth), close.repeat(depth))
}

fn nested(open: &str, middle: &str, close: &str) -> String {
    nested_at(DEPTH, open, middle, close)
}

fn allowed_shapes() -> Vec<(&'static str, String)> {
    let value = |code: String| format!("val a = {code}\n");
    let nested = |open, middle, close| nested_at(ALLOWED_NESTING, open, middle, close);
    let repeated = |code: &str| code.repeat(ALLOWED_DEPTH);
    vec![
        ("allowed calls", value(format!("b{}", repeated(".c()")))),
        ("allowed casts", value(format!("b{}", repeated(" as C")))),
        ("allowed asserted", value(format!("b{}", repeated("!!")))),
        ("allowed sum", value(format!("b{}", repeated(" + b")))),
        ("allowed dots", format!("import a{}\n", repeated(".b"))),
        ("allowed parentheses", value(nested("(", "1", ")"))),
        ("allowed lambdas", value(nested("{ ", "1", " }"))),
        (
            "allowed tries",
            value(nested("try { ", "1", " } finally { }")),
        ),
        ("allowed classes", nested("class A {\n", "", "}\n")),
    ]
}

fn shapes() -> Vec<(&'static str, String)> {
    let value = |code: String| format!("val a = {code}\n");
    vec![
        ("parentheses", value(nested("(", "1", ")"))),
        ("open parentheses", value("(".repeat(DEPTH))),
        ("lambdas", value(nested("{ ", "1", " }"))),
        ("open braces", "{".repeat(DEPTH)),
        ("calls", value(nested("f(", "1", ")"))),
        ("indexes", value(nested("a[", "1", "]"))),
        ("chained calls", value(format!("b{}", ".c()".repeat(DEPTH)))),
        ("chained lambdas", value(format!("b{}", "{}".repeat(WIDTH)))),
        ("casts", value(format!("b{}", " as C".repeat(DEPTH)))),
        ("not", value(format!("{}b", "!".repeat(DEPTH)))),
        ("asserted", value(format!("b{}", "!!".repeat(DEPTH)))),
        ("minus", value(format!("{}b", "- ".repeat(DEPTH)))),
        ("sum", value(vec!["b"; DEPTH].join(" + "))),
        ("elvis", value(vec!["b"; DEPTH].join(" ?: "))),
        ("infix", value(vec!["b"; DEPTH + 1].join(" "))),
        (
            "else if",
            value(format!("{}1", "if (b) 1 else ".repeat(DEPTH))),
        ),
        (
            "ifs",
            format!("fun f() {{\n{}g()\n}}\n", "if (b) ".repeat(DEPTH)),
        ),
        (
            "whiles",
            format!("fun f() {{\n{}g()\n}}\n", "while (b) ".repeat(DEPTH)),
        ),
        ("whens", value(nested("when { else -> ", "1", " }"))),
        ("tries", value(nested("try { ", "1", " } finally { }"))),
        ("templates", value(nested("\"${", "b", "}\""))),
        ("raw templates", value(nested("\"\"\"${", "b", "}\"\"\""))),
        ("comments", nested("/*", "a", "*/")),
        ("open comments", "/*".repeat(DEPTH)),
        (
            "types",
            format!("val a: {} = b\n", nested("List<", "Int", ">")),
        ),
        (
            "type parentheses",
            format!("val a: {} = b\n", nested("(", "Int", ")")),
        ),
        (
            "function types",
            format!("val a: {}Int = b\n", "() -> ".repeat(DEPTH)),
        ),
        (
            "nullable types",
            format!("val a: Int{} = b\n", "?".repeat(DEPTH)),
        ),
        ("classes", nested("class A {\n", "", "}\n")),
        ("functions", nested("fun f() {\n", "", "}\n")),
        ("labels", value(format!("{}b", "a@ ".repeat(DEPTH)))),
        ("annotations", format!("{}val a = 1\n", "@A(".repeat(DEPTH))),
        ("annotated", value(format!("{}b", "@A ".repeat(WIDTH)))),
        ("dots", format!("import a{}\n", ".b".repeat(DEPTH))),
        ("destructuring", nested("val (", "a", ") = b")),
        (
            "contexts",
            format!("{}fun f() {{}}\n", "context(A) ".repeat(WIDTH)),
        ),
        (
            "links",
            format!("/** {} */\nval a = 1\n", nested("[", "a", "]")),
        ),
        ("objects", value(nested("object { val a = ", "1", " }"))),
        (
            "bounds",
            format!("fun <{}> f() {{}}\n", nested("A : B<", "C", ">")),
        ),
        (
            "assignments",
            format!("fun f() {{\n{}1\n}}\n", "a = ".repeat(DEPTH)),
        ),
        (
            "returns",
            format!("fun f() {{\n{}1\n}}\n", "return ".repeat(DEPTH)),
        ),
        (
            "throws",
            format!("fun f() {{\n{}a\n}}\n", "throw ".repeat(DEPTH)),
        ),
    ]
}

fn run_all(shapes: &[(&str, String)], seconds: u64) {
    let mut config = Config::default();
    config.limits.time = Some(Duration::from_secs(seconds));
    let next = AtomicUsize::new(0);
    let work = || {
        while let Some((name, source)) = shapes.get(next.fetch_add(1, Ordering::Relaxed)) {
            let crashed = "The formatter stopped unexpectedly";
            if let Err(failure) = format(source, "A.kt", &config) {
                assert_ne!(failure.message, crashed, "{name}");
            }
            for path in ["A.kt", "a.kts"] {
                if let (_, Some(failure)) = lint(source, path, &config) {
                    assert_ne!(failure.message, crashed, "{name}");
                }
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(work);
        }
    });
}

#[test]
fn code_that_is_nested_too_deeply_does_not_overflow_the_stack() {
    run_all(&shapes(), 1);
}

#[test]
fn code_that_is_nested_just_below_the_limit_does_not_overflow_the_stack() {
    run_all(&allowed_shapes(), 3);
}

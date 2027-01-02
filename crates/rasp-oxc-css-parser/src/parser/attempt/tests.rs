use crate::{Allocator, ParserBuilder, Syntax, ast::Stylesheet, error::ErrorKind};

const LEVELS: usize = 24;

struct Reading {
    ast: Result<String, String>,
    gave_up: bool,
    tokens: usize,
    arena: usize,
}

fn read(source: &str, syntax: Syntax, limit: Option<usize>) -> Reading {
    let allocator = Allocator::default();
    let mut parser = ParserBuilder::new(&allocator, source).syntax(syntax).comments().build();
    if let Some(limit) = limit {
        parser.cursor.tokenizer.unread = limit;
    }
    let before = parser.cursor.tokenizer.unread;
    let ast = parser.parse::<Stylesheet>();
    let gave_up = matches!(&ast, Err(error) if matches!(error.kind, ErrorKind::TooManyAttempts));
    Reading {
        ast: ast
            .map(|ast| format!("{ast:?} {:?} {:?}", parser.recoverable_errors(), parser.comments()))
            .map_err(|error| format!("{error:?}")),
        gave_up,
        tokens: before - parser.cursor.tokenizer.unread,
        arena: allocator.used_bytes(),
    }
}

fn nested(
    before: &str,
    open: &str,
    inner: &str,
    close: &str,
    after: &str,
    levels: usize,
) -> String {
    format!("{before}{}{inner}{}{after}", open.repeat(levels), close.repeat(levels))
}

const FAMILIES: &[(Syntax, &str, &str, &str, &str, &str)] = &[
    (Syntax::Css, "a { --b: ", "url(", "", "", " }"),
    (Syntax::Css, "", "a:b{", "x", "}", " { b: c }"),
    (Syntax::Css, "@media ", "url(", "", "", " { a { b: c } }"),
    (Syntax::Scss, "a { b: ", "(", "", "", " }"),
    (Syntax::Scss, "a { b: ", "url(", "", "", " }"),
    (Syntax::Scss, "a { b: ", "f(", "x !", ")", " }"),
    (Syntax::Scss, "a { b: ", "(calc(", "x !", "))", " }"),
    (Syntax::Scss, "a { b: ", "([(", "x", "}])", " }"),
    (Syntax::Scss, "a { b: ", "(", "x", "", " }"),
    (Syntax::Scss, "a { b: ", "min(", "x", "]", " }"),
    (Syntax::Scss, "a { --b: ", "(", "x !", ")", " }"),
    (Syntax::Scss, "@container ", "(", "x", ":1)", " { a { b: c } }"),
    (Syntax::Scss, "$a: ", "(", "x", ":1)", ";"),
    (Syntax::Scss, "", "a:b c{", "x", "}", ""),
    (Syntax::Scss, "a { @include a(", "-(", "", "", "); }"),
    (Syntax::Scss, "@if ", "m.f(", "x !", ")", " { a { b: c } }"),
    (Syntax::Scss, "a", ":is(a ", "x !", ")", " { b: c }"),
    (Syntax::Scss, "", "a{b:url(\"", "", "c\")}", ""),
    (Syntax::Scss, "", "a{b:f((", "x", "))}", ""),
    (Syntax::Less, "", "a{b:url(\"", "", "c\")}", ""),
    (Syntax::Less, "@media ", "url(", "", "", " { a { b: c } }"),
    (Syntax::Less, "@document ", "url(", "", "", " { a { b: c } }"),
    (Syntax::Less, "@layer ", "@r: {", "x !", "}", ";"),
];

#[test]
fn work_on_nested_brackets_grows_no_faster_than_the_square_of_the_depth() {
    for (syntax, before, open, inner, close, after) in FAMILIES {
        let source = nested(before, open, inner, close, after, LEVELS);
        let reading = read(&source, *syntax, None);
        assert!(!reading.gave_up, "{syntax:?} {before}{open}");
        let square = source.len() * LEVELS;
        assert!(
            reading.tokens < 8 * square,
            "{syntax:?} {before}{open} read {} tokens of {} bytes",
            reading.tokens,
            source.len()
        );
        assert!(
            reading.arena < 400 * square,
            "{syntax:?} {before}{open} used {} bytes of memory",
            reading.arena
        );
    }
}

#[test]
fn unclosed_urls_do_not_keep_the_rest_of_the_file_once_per_level() {
    let rest = ".a { color: red; margin: 0 auto; }\n".repeat(1000);
    for syntax in [Syntax::Css, Syntax::Scss, Syntax::Less] {
        let source = format!("a {{ b: {}\n{rest}", "url(".repeat(20));
        let reading = read(&source, syntax, None);
        assert!(!reading.gave_up);
        assert!(
            reading.arena < 600 * source.len(),
            "{syntax:?} used {} bytes of memory",
            reading.arena
        );
    }
}

#[test]
fn a_file_that_takes_too_much_memory_is_refused() {
    let rest = ".a { color: red; margin: 0 auto; }\n".repeat(1000);
    let source = format!("a {{ b: {}\n{rest}", "url(".repeat(40));
    let allocator = Allocator::default();
    let mut parser = ParserBuilder::new(&allocator, &source).syntax(Syntax::Scss).build();
    parser.cursor.tokenizer.most_memory = 1 << 20;
    let error = parser.parse::<Stylesheet>().unwrap_err();
    assert!(matches!(error.kind, ErrorKind::TooManyAttempts));
    assert!(allocator.used_bytes() < 2 << 20, "{}", allocator.used_bytes());
}

fn read_on_a_large_stack(source: String, syntax: Syntax) -> Reading {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || read(&source, syntax, None))
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn deep_blocks_inside_arguments_are_not_read_again_at_every_level() {
    let source = nested("", "a{b:f(", &"a:b;".repeat(30_000), ")}", "", 60);
    let reading = read_on_a_large_stack(source, Syntax::Scss);
    assert!(reading.ast.is_ok() && !reading.gave_up);
    assert!(reading.tokens <= 241_314, "{}", reading.tokens);
}

#[test]
fn deep_blocks_with_comments_are_read_as_often_as_they_need() {
    let source = nested("", "a{b:f(", &"a:b;/**/".repeat(30_000), ")}", "", 60);
    let reading = read_on_a_large_stack(source, Syntax::Scss);
    assert!(reading.ast.is_ok() && !reading.gave_up);
    assert!(reading.tokens > 1 << 22, "{}", reading.tokens);
}

#[test]
fn blocks_inside_arguments_are_read_as_often_at_any_depth() {
    for (syntax, open, close) in [
        (Syntax::Scss, "a{b:url(\"", "c\")}"),
        (Syntax::Scss, "a{b:f(", ")}"),
        (Syntax::Less, "a{b:url(\"", "c\")}"),
    ] {
        let tokens = |levels: usize| {
            let source = nested("", open, "x", close, "", levels);
            let reading = read_on_a_large_stack(source, syntax);
            assert!(!reading.gave_up && reading.ast.is_ok(), "{syntax:?} {open}");
            reading.tokens
        };
        let (few, many) = (tokens(20), tokens(80));
        assert!(many < 5 * few, "{syntax:?} {open} {few} {many}");
    }
}

#[test]
fn a_call_after_a_less_import_does_not_end_the_parser() {
    let reading = read("@import \"a\" @r();", Syntax::Less, None);
    assert!(!reading.gave_up);
}

#[test]
fn a_file_that_takes_too_many_attempts_is_refused() {
    let rest = ".a { color: red; margin: 0 auto; }\n".repeat(1000);
    let source = format!("a {{ b: {}\n{rest}", "url(".repeat(40));
    let reading = read(&source, Syntax::Scss, Some(100_000));
    assert!(reading.gave_up);
    assert_eq!(
        ErrorKind::TooManyAttempts.to_string(),
        "too many brackets are nested or left open to read the file"
    );
}

#[test]
fn running_out_of_attempts_never_gives_a_different_tree() {
    for (syntax, before, open, inner, close, after) in FAMILIES {
        for levels in [1, 3] {
            let source = format!(
                "// a\n@page a {{ b: c }}\n/* d */ @media (a: b) {{ a:hover {{ b: url(c) }} }}\n{}",
                nested(before, open, inner, close, after, levels)
            );
            let source = if *syntax == Syntax::Css { &source[5..] } else { &source };
            let full = read(source, *syntax, None);
            for limit in 0..=full.tokens + 2 {
                let cut = read(source, *syntax, Some(limit));
                if limit > full.tokens {
                    assert_eq!(cut.ast, full.ast, "{source}");
                } else {
                    assert!(cut.gave_up, "{limit} of {}: {source}", full.tokens);
                }
            }
        }
    }
}

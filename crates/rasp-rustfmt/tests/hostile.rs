#![cfg(test)]

use std::time::{Duration, Instant};

use rasp_rustfmt::{Channel, Config, format_without_hidden_failures as format};

const LIMITS: &[&str] = &[
    "too complex to format",
    "nested too deeply to format",
    "delimiters are nested too deeply",
];

fn check(name: &str, text: &str) {
    match format(text, &Config::default()) {
        Ok(formatted) => assert_eq!(
            format(&formatted, &Config::default()).as_deref(),
            Ok(formatted.as_str()),
            "{name} changes again on a second run"
        ),
        Err(error) => assert!(
            !error.message.contains("the formatter failed"),
            "{name}: {error}"
        ),
    }
}

fn refusal(name: &str, text: &str) -> Option<String> {
    let config = Config::from_toml("", Some("2024"), Channel::Stable).unwrap();
    match format(text, &config) {
        Ok(formatted) => {
            assert_eq!(
                format(&formatted, &config).as_deref(),
                Ok(formatted.as_str()),
                "{name} changes again on a second run"
            );
            None
        }
        Err(error) => Some(error.message),
    }
}

#[test]
fn endless_nesting_never_crashes() {
    let cases = [
        ("not", "let _ = ", "!", "x", "", ";"),
        ("borrow", "let _ = ", "& ", "x", "", ";"),
        ("return", "", "return ", "x", "", ";"),
        ("closure", "let _ = ", "|| ", "x", "", ";"),
        ("closure block", "let _ = ", "|| {", "x", "}", ";"),
        ("sum", "let _ = x", " + y", "", "", ";"),
        ("assignment", "x", " = x", "", "", ";"),
        ("method", "let _ = x", ".y()", "", "", ";"),
        ("field", "let _ = x", ".y", "", "", ";"),
        ("index", "let _ = x", "[0]", "", "", ";"),
        ("call", "let _ = x", "()", "", "", ";"),
        ("question", "let _ = x", "?", "", "", ";"),
        ("cast", "let _ = x", " as u8", "", "", ";"),
        ("range", "let _ = ", "..(", "x", ")", ";"),
        ("else if", "", "if x { a } else ", "{ b }", "", ""),
        ("let chain", "if x", " && let A = b", "", "", " {}"),
        ("parens", "let _ = ", "(", "x", ")", ";"),
        ("blocks", "", "{", "x", "}", ""),
        ("arrays", "let _ = ", "[", "x", "]", ";"),
        ("matches", "let _ = ", "match x { _ => ", "x", "}", ";"),
        ("modules", "", "mod a {", "", "}", ""),
        ("reference type", "let _: ", "&", "x", "", ";"),
        ("pointer type", "let _: ", "*const ", "x", "", ";"),
        ("function type", "let _: ", "fn() -> ", "x", "", ";"),
        ("generic type", "let _: ", "A<", "x", ">", ";"),
        ("path type", "let _: ", "<", "x", " as A>::B", ";"),
        ("bounds", "let _: impl A", " + B", "", "", ";"),
        ("reference pattern", "let ", "&", "x", "", " = y;"),
        ("at pattern", "let ", "a @ ", "x", "", " = y;"),
        ("or pattern", "let (a", " | b", "", "", ") = y;"),
        ("labels", "", "'a: loop {", "", "}", ""),
        ("attributes", "", "#[a] ", "x", "", ";"),
        ("async", "", "async move { ", "x", "}", ""),
        ("unsafe", "", "unsafe {", "x", "}", ""),
        ("path", "x", "::x", "", "", ";"),
        ("use tree", "use ", "a::{", "b", "}", ";"),
        ("statements", "", "x;", "", "", ""),
        ("macro", "", "m!{", "x", "}", ""),
        ("comment", "", "/* ", "x", "*/", ""),
        ("yield", "", "yield ", "x", "", ";"),
        ("semicolons", "", ";", "", "", ""),
        ("let else", "", "let x = y else {", "", "};", ""),
        ("generic call", "x", "::<A", "", ">", "();"),
    ];
    std::thread::scope(|scope| {
        for depth in [100, 100_000] {
            for (name, before, unit, middle, close, after) in cases {
                let text = format!(
                    "fn main() {{ {before}{}{middle}{}{after} }}\n",
                    unit.repeat(depth),
                    close.repeat(depth)
                );
                _ = scope.spawn(move || {
                    let refused = refusal(name, &text);
                    let may_be_refused =
                        depth > 100 || ["closure", "closure block", "async"].contains(&name);
                    let is_fine = refused
                        .as_ref()
                        .is_none_or(|why| may_be_refused && LIMITS.contains(&why.as_str()));
                    assert!(is_fine, "{depth} of {name}: {refused:?}");
                });
            }
        }
    });
}

#[test]
fn broken_input_is_refused_and_never_crashes() {
    let source = include_str!("../src/comment.rs");
    let ends = source.char_indices().map(|(index, _)| index).step_by(997);
    std::thread::scope(|scope| {
        for end in ends {
            let (start, rest) = source.split_at(end);
            _ = scope.spawn(move || {
                for text in [start, rest] {
                    check("a cut file", text);
                }
            });
        }
    });
}

#[test]
fn extreme_options_never_crash() {
    const HUGE: &str = "tab_spaces = 9223372036854775807\n";
    let sample = "struct A<B, C>(B, C)\nwhere\n    B: D;\n\nenum E<const N: usize, M: Fn(u8)> {\n    A(u8),\n    B { c: u8 },\n}\n\nimpl<T> A<T, T>\nwhere\n    T: Clone,\n{\n    fn f(&self) {\n\t\tlet a = match b {\n            c => \"d\\\n   e\",\n        };\n        a;\n    }\n}\n\nmacro_rules! m {\n    ($a:expr) => {\n        g(\n\t\t\t$a,\n            \"b\n c\",\n        )\n    };\n}\n";
    let wide = format!("///{}x\nfn  f() {{}}\n", " ".repeat(70_000));
    let tabs = format!("///{}x\nfn  f() {{}}\n", "\t".repeat(17_000));
    let attribute = format!("#[doc = \"{}x\"]\nfn  f() {{}}\n", " ".repeat(70_000));
    let hashes = format!(
        "/// some \"{} some words\nfn  f() {{}}\n",
        "#".repeat(200_000)
    );
    let names = format!("enum A {{ B = 1, {} = 2 }}\n", "C".repeat(70_000));
    for (options, text) in [
        (HUGE.to_owned(), sample),
        (format!("{HUGE}hard_tabs = true\n"), sample),
        (format!("{HUGE}indent_style = \"Visual\"\n"), sample),
        ("tab_spaces = 65536\n".to_owned(), sample),
        (
            "tab_spaces = 0\nhard_tabs = true\n".to_owned(),
            "fn f() { a; }\n",
        ),
        ("tab_spaces = 0\n".to_owned(), sample),
        ("max_width = 5\n".to_owned(), "enum Enum<usize,M:u8>{A}\n"),
        ("max_width = 0\n".to_owned(), sample),
        ("wrap_comments = true\n".to_owned(), &wide),
        ("normalize_comments = true\n".to_owned(), &tabs),
        ("normalize_doc_attributes = true\n".to_owned(), &attribute),
        (
            "wrap_comments = true\ncomment_width = 40\n".to_owned(),
            &hashes,
        ),
        ("enum_discrim_align_threshold = 100000\n".to_owned(), &names),
    ] {
        let config = Config::from_toml(&options, Some("2021"), Channel::Nightly).unwrap();
        let start = Instant::now();
        let result = format(text, &config);
        assert!(start.elapsed() < Duration::from_secs(20), "{options}");
        if let Err(error) = result {
            assert!(
                !error.message.contains("the formatter failed"),
                "{options}: {error}"
            );
        }
    }
}

#[test]
fn a_comment_behind_every_import_stays_cheap() {
    let names = (0..5_000).fold(String::new(), |text, at| text + &format!("b{at}, // a\n"));
    let start = Instant::now();
    let text = format!("use a::{{\n{names}}};\nfn  f() {{}}\n");
    assert_eq!(refusal("a commented import", &text), None);
    let long = "z".repeat(300_000);
    let lines = (0..5_000).fold(String::new(), |text, at| {
        text + &format!("use b{at}; // a\n")
    });
    for text in [
        format!("use a::{{{long},\n{names}}};\nfn  f() {{}}\n"),
        format!("use {long};\n{lines}fn  f() {{}}\n"),
    ] {
        assert_eq!(
            refusal("a long import", &text).as_deref(),
            Some("too complex to format")
        );
    }
    assert!(start.elapsed() < Duration::from_secs(20));
}

#[test]
fn a_wide_and_deep_import_is_refused_before_it_fills_the_memory() {
    let path = "a::{".repeat(200);
    let names = "b, ".repeat(100_000);
    let text = format!("use {path}{names}{};\nfn  f() {{}}\n", "}".repeat(200));
    assert_eq!(
        refusal("a wide import", &text).as_deref(),
        Some("too complex to format")
    );
}

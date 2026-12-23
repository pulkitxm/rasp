#![cfg(test)]

use rasp_rustfmt::{Config, format};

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
        ("range", "let _ = ", "..", "x", "", ";"),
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
        ("path type", "let _: ", "<A as ", "x", ">::B", ";"),
        ("bounds", "let _: impl A", " + B", "", "", ";"),
        ("reference pattern", "let ", "&", "x", "", " = y;"),
        ("at pattern", "let ", "a @ ", "x", "", " = y;"),
        ("box pattern", "let ", "box ", "x", "", " = y;"),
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
                _ = scope.spawn(move || check(name, &text));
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

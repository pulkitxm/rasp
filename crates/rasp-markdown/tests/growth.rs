#[path = "../../../tests/support/growth.rs"]
mod growth;

use markdown::{Constructs, ParseOptions};

fn options() -> ParseOptions {
    ParseOptions {
        constructs: Constructs {
            gfm_autolink_literal: true,
            gfm_footnote_definition: true,
            gfm_label_start_footnote: true,
            gfm_strikethrough: true,
            gfm_table: true,
            ..Constructs::mdx()
        },
        ..ParseOptions::default()
    }
}

#[test]
fn a_long_text_is_read_in_a_straight_line() {
    for (unit, after, end) in [
        ("a b\n\n", "", ""),
        ("a\n", "", ""),
        ("- a\n", "", ""),
        ("*a* ", "", ""),
        ("*a ", "", ""),
        ("a* ", "", ""),
        ("_a* ", "", ""),
        ("*a_ ", "", ""),
        ("~a~~ ", "", ""),
        ("[*a](b) c* ", "", ""),
        ("[a](b) ", "", ""),
        ("[a](", "", ""),
        ("[a ", "]", "\n[a]: b\n"),
        ("[a ", "[a](b) ", ""),
        ("![a](b) ", "", ""),
        ("[^a ", "]", "\n[^a]: b\n"),
        ("`a ``b ", "", ""),
        ("[a](b (c ", "", ""),
        ("www.a_", "", ""),
        ("{a}\n\n", "", ""),
        ("<A/>\n", "", ""),
    ] {
        let text = |count: usize| format!("{}\n{}\n{end}", unit.repeat(count), after.repeat(count));
        let options = options();
        growth::in_a_straight_line(unit, 4_000, text, |text| {
            drop(markdown::to_mdast(text, &options));
        });
    }
}

#[test]
fn many_definitions_are_found_in_a_straight_line() {
    let text = |count: usize| {
        let part = |make: fn(usize) -> String| (0..count).map(make).collect::<String>();
        part(|n| format!("[a{n}]: b\n")) + "\n" + &part(|n| format!("[a{n}] [^b{n}]\n"))
    };
    let options = options();
    growth::in_a_straight_line("definitions", 8_000, text, |text| {
        drop(markdown::to_mdast(text, &options));
    });
}

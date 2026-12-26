#![cfg(feature = "js")]

use std::io::Write as _;
use std::process::{Command, Output, Stdio};

fn format(name: &str, text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", name])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn formatted(name: &str, text: &str) -> String {
    let output = format(name, text);
    assert!(
        output.status.success(),
        "{text}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_comma_at_the_end_of_a_value_stays() {
    let source = ":root {
  --shadow: 0 0 1px red,;
  --fonts: Inter, Arial, ;
  --comma: ,;
  --important: Inter,!important;
  font-family: Inter,;
  transition:
    color 1s,
    width 1s,;
}
";
    let expected = ":root {
  --shadow: 0 0 1px red,;
  --fonts: Inter, Arial,;
  --comma: ,;
  --important: Inter, !important;
  font-family: Inter,;
  transition:
    color 1s,
    width 1s,;
}
";
    for name in ["input.css", "input.less"] {
        assert_eq!(formatted(name, source), expected, "{name}");
        assert_eq!(formatted(name, expected), expected, "{name}");
    }
}

#[test]
fn a_comma_that_makes_a_list_stays_in_scss() {
    let source = "$fonts: \"Inter\",;
:root {
  $sizes: 1px,;
  --shadow: 0 0 1px red,;
  --fonts: Inter, Arial, ;
  --comma: ,;
  --important: Inter,!important;
  font-family: Inter,;
}
";
    let expected = "$fonts: \"Inter\",;
:root {
  $sizes: 1px,;
  --shadow: 0 0 1px red,;
  --fonts: Inter, Arial,;
  --comma: ,;
  --important: Inter, !important;
  font-family: Inter;
}
";
    assert_eq!(formatted("input.scss", source), expected);
    assert_eq!(formatted("input.scss", expected), expected);
}

#[test]
fn a_comma_after_the_only_item_changes_nothing_before_it() {
    let source = "$map: (a: b),;
$fonts: \"A Font With A Long Name\" \"Another Font With A Long Name\" \"One More Font\",;
$list: \"Inter\", // c
;
$items: b, c,;
";
    let expected = "$map: (
  a: b,
),;
$fonts: \"A Font With A Long Name\" \"Another Font With A Long Name\"
  \"One More Font\",;
$list: \"Inter\", // c
;
$items: b, c;
";
    assert_eq!(formatted("input.scss", source), expected);
    assert_eq!(formatted("input.scss", expected), expected);
}

#[test]
fn a_comma_at_the_end_of_a_less_variable_is_dropped() {
    let source = "@fonts: Inter,;\n@items: b, c,;\n";
    let expected = "@fonts: Inter;\n@items: b, c;\n";
    assert_eq!(formatted("input.less", source), expected);
    assert_eq!(formatted("input.less", expected), expected);
}

#[test]
fn comments_stay_on_their_side_of_a_last_comma() {
    let source = "a {
  --fonts: a,b,/* c */;
  --shadow: a /* c */,;
  font-family: a,/* c */;
  transition: a 1s, b 1s, /* c */;
  transition: a 1s, b 1s /* c */ , /* d */;
}
";
    let expected = "a {
  --fonts: a, b, /* c */;
  --shadow: a /* c */,;
  font-family: a, /* c */;
  transition:
    a 1s,
    b 1s, /* c */;
  transition:
    a 1s,
    b 1s /* c */, /* d */;
}
";
    for name in ["input.css", "input.less"] {
        assert_eq!(formatted(name, source), expected, "{name}");
        assert_eq!(formatted(name, expected), expected, "{name}");
    }
}

const BLOCK: &str = "{\n  a: b;\n}\n";

fn assert_formats(name: &str, source: &str, expected: &str) {
    for source in [source, expected, &source.replace('\n', "\r\n")] {
        let printed = formatted(name, source).replace("\r\n", "\n");
        assert_eq!(printed, expected, "{source}");
    }
}

#[test]
fn comments_around_a_comma_that_ends_a_prelude_stay_in_order_before_the_block() {
    for (source, head) in [
        ("@while a // c\n , {a: b}\n", "@while a, // c\n"),
        ("@while a, // c\n {a: b}\n", "@while a, // c\n"),
        ("@if a // c\n , {a: b}\n", "@if a, // c\n"),
        ("@each $a in b // c\n , {a: b}\n", "@each $a in b, // c\n"),
        (
            "@while a // c\n , /* d */ {a: b}\n",
            "@while a, // c\n  /* d */\n",
        ),
        (
            "@while a // c\n , // d\n {a: b}\n",
            "@while a, // c\n// d\n",
        ),
        (
            "@while a // c\n // d\n , // e\n {a: b}\n",
            "@while a, // c\n// d\n// e\n",
        ),
        (
            "@each $a in b // c\n // d\n , {a: b}\n",
            "@each $a in b, // c\n// d\n",
        ),
        (
            "@each $a in b // c\n , // d\n {a: b}\n",
            "@each $a in b, // c\n// d\n",
        ),
        ("@if a // c\n // d\n , {a: b}\n", "@if a, // c\n// d\n"),
        ("@if a /* c */ // d\n , {a: b}\n", "@if a /* c */, // d\n"),
        ("@while a, b // c\n , {a: b}\n", "@while a, b // c\n"),
        ("@while a, b /* c */ , {a: b}\n", "@while a, b /* c */ "),
        (
            "@each $a in b, c // d\n , {a: b}\n",
            "@each $a in b, c // d\n",
        ),
        (
            "@each $a in b, c /* d */ , {a: b}\n",
            "@each $a in b, c /* d */ ",
        ),
    ] {
        assert_formats("a.scss", source, &format!("{head}{BLOCK}"));
    }
}

#[test]
fn line_comments_around_the_last_comma_stay_in_order() {
    for (source, expected) in [
        (
            "$x: (a // c\n , // d\n);\n",
            "$x: (\n  a, // c\n  // d\n);\n",
        ),
        (
            "$x: [a // c\n // d\n , // e\n];\n",
            "$x: [\n  a, // c\n  // d\n  // e\n];\n",
        ),
        (
            "@debug a // c\n , // d\n ;\n",
            "@debug a, // c\n  ;\n// d\n",
        ),
    ] {
        assert_formats("a.scss", source, expected);
    }
}

#[test]
fn a_block_after_a_comma_is_an_item_in_less() {
    assert_formats(
        "a.less",
        "@x: f(a // c\n , {b: c});\n",
        "@x: f(\n  a,\n  // c\n  {\n      b: c;\n    }\n);\n",
    );
}

#[test]
fn a_comma_that_makes_a_list_of_one_value_stays_behind_an_each() {
    for (source, head) in [
        ("@each $a in $list,{a: b}", "@each $a in $list, "),
        ("@each $a in $list{a: b}", "@each $a in $list "),
        ("@each $a in $list,c,{a: b}", "@each $a in $list, c "),
        ("@if $a,{a: b}", "@if $a, "),
        ("@while $a,{a: b}", "@while $a, "),
    ] {
        assert_formats("a.scss", source, &format!("{head}{BLOCK}"));
    }
}

#[test]
fn a_comment_before_a_dropped_comma_stays_before_the_block_in_css_and_less() {
    for (source, head) in [
        ("@while a /* c */, {a: b}\n", "@while a /* c */ "),
        ("@if a, b /* c */ , {a: b}\n", "@if a, b /* c */ "),
        ("@each $a in b /* c */, {a: b}\n", "@each $a in b /* c */ "),
    ] {
        for name in ["a.css", "a.less"] {
            assert_formats(name, source, &format!("{head}{BLOCK}"));
        }
    }
    let source = "@while a // c\n , {a: b}\n";
    assert_formats("a.less", source, &format!("@while a // c\n{BLOCK}"));
}

#[test]
fn comments_between_two_commas_print_once_before_the_block() {
    for (source, head) in [
        ("@while a, // c\n , {a: b}\n", "@while a, // c\n"),
        ("@while a, /* c */ , {a: b}\n", "@while a, /* c */ "),
        ("@while a, b, /* c */ , {a: b}\n", "@while a, b /* c */ "),
        (
            "@while a, /* c */ , /* d */ , {a: b}\n",
            "@while a, /* c */ /* d */ ",
        ),
        ("@each $a in b, // c\n , {a: b}\n", "@each $a in b, // c\n"),
        ("@if a, // c\n , {a: b}\n", "@if a, // c\n"),
    ] {
        assert_formats("a.scss", source, &format!("{head}{BLOCK}"));
    }
    let saved = include_str!("fixtures/fuzz/comment-between-two-commas.scss");
    assert_eq!(
        formatted("a.scss", saved),
        "@while size, //\n{\n}\nmixinfacb {\n}\n"
    );
}

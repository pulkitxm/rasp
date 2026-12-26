#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

#[test]
fn an_element_that_ends_the_left_side_of_a_less_than_sign_keeps_its_parentheses() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for (source, expected) in [
        (
            include_str!("fixtures/fuzz/element-between-greater-than-and-less-than.tsx"),
            "a > (<div />) < T;\n",
        ),
        ("x = (a + (<div/>)) < b\n", "x = a + (<div />) < b;\n"),
        ("x = a + b * (<></>) < c\n", "x = a + b * (<></>) < c;\n"),
    ] {
        let output = prettier::format_stdin(rasp, &["fmt"], "element.tsx", source);
        assert_eq!(output.status.code(), Some(0), "{source}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        let again = prettier::format_stdin(rasp, &["fmt"], "element.tsx", expected);
        assert_eq!(String::from_utf8_lossy(&again.stdout), expected);
    }
    for source in [
        "x = (<div/>) < b\n",
        "x = a > (<div/>) <= b\n",
        "x = b < (<div/>)\n",
        "x = a + (<div/>) + (b < c)\n",
    ] {
        assert_matches_prettier("element.tsx", source);
    }
}

#![cfg(feature = "js")]

#[path = "support/formatted.rs"]
mod formatted;
use formatted::formatted;

#[test]
fn a_fraction_of_zeros_goes() {
    assert_eq!(
        formatted("a.css", "a {\n  b: 8.0pt 8.50px;\n}\n"),
        "a {\n  b: 8pt 8.5px;\n}\n"
    );
}

#[test]
fn the_dot_stays_in_conditions_and_style_attributes() {
    let kept = "@media (min-width: 8.px) {\n  a {\n    b: c;\n  }\n}\n@supports (width: 8.px) {\n  a {\n    b: c;\n  }\n}\n";
    assert_eq!(formatted("a.css", kept), kept);
    let page = "<p style=\"width: 8.px\">a</p>\n";
    assert_eq!(formatted("a.html", page), page);
}

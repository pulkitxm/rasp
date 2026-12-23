#![cfg(feature = "js")]

#[path = "support/formatted.rs"]
mod formatted;

use formatted::formatted;

#[test]
fn a_dot_after_a_number_keeps_the_declaration_invalid() {
    let kept = "a {\n  b: 8.pt;\n  c: 8.;\n  d: 8. 1px;\n  e: 8.%;\n  f: -8.e3px;\n}\n";
    assert_eq!(formatted("a.css", kept), kept);
    let page = "<style>\n  a {\n    b: 8.pt;\n  }\n</style>\n";
    assert_eq!(formatted("a.html", page), page);
}

#[test]
fn a_fraction_of_zeros_goes() {
    assert_eq!(
        formatted("a.css", "a {\n  b: 8.0pt 8.50px;\n}\n"),
        "a {\n  b: 8pt 8.5px;\n}\n"
    );
}

#[test]
fn a_comment_after_the_dot_is_no_division() {
    let kept = "a {\n  b: 8. /*c*/ 1px;\n  c: 8./*c*/;\n}\n";
    let printed = formatted("a.css", kept);
    assert_eq!(printed.matches("8.").count(), 2, "{printed}");
    assert_eq!(formatted("a.css", &printed), printed);
    assert_eq!(
        formatted("a.css", "a {\n  b: 16./9;\n  c: 16/9.;\n}\n"),
        "a {\n  b: 16/9;\n  c: 16/9.;\n}\n"
    );
}

#[test]
fn sass_and_less_keep_the_dot_in_a_custom_property() {
    for name in ["a.scss", "a.less"] {
        assert_eq!(
            formatted(name, "a {\n  --x: 8.pt;\n  b: 8.pt;\n}\n"),
            "a {\n  --x: 8.pt;\n  b: 8pt;\n}\n"
        );
        let divided = "a {\n  --x: a / 8.pt / b;\n  --y: 16./9;\n}\n";
        assert_eq!(formatted(name, divided), divided);
    }
}

#[test]
fn the_dot_stays_in_conditions_and_style_attributes() {
    let kept = "@media (min-width: 8.px) {\n  a {\n    b: c;\n  }\n}\n@supports (width: 8.px) {\n  a {\n    b: c;\n  }\n}\n";
    assert_eq!(formatted("a.css", kept), kept);
    let page = "<p style=\"width: 8.px\">a</p>\n";
    assert_eq!(formatted("a.html", page), page);
}

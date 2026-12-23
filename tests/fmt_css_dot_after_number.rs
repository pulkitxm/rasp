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

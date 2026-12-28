#![cfg(feature = "js")]

#[path = "support/formatted.rs"]
mod formatted;
use formatted::formatted;

#[test]
fn a_subtraction_after_a_glued_comment_stays_a_subtraction() {
    for (value, expected) in [
        ("$a/* c */ -$b", "$a /* c */ - $b"),
        ("$a/* c */ -$b $c", "$a /* c */ - $b $c"),
        ("f(2)/* c */ -$b", "f(2) /* c */ - $b"),
        ("$a/* c */ -(1px)", "$a /* c */ - (1px)"),
        ("$a/* c */-$b", "$a /* c */ - $b"),
        ("$a/* c */ -2px", "$a /* c */ -2px"),
        ("$a -$b", "$a -$b"),
    ] {
        let expected = format!("a {{\n  width: {expected};\n}}\n");
        assert_eq!(
            formatted("a.scss", &format!("a {{ width: {value}; }}")),
            expected
        );
        assert_eq!(formatted("a.scss", &expected), expected);
    }
}

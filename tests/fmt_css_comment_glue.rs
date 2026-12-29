#![cfg(feature = "js")]

#[path = "support/formatted.rs"]
mod formatted;
use formatted::formatted;

fn assert_kept(name: &str, pages: &[(&str, &str)]) {
    for &(page, expected) in pages {
        let once = formatted(name, page);
        assert_eq!(once, expected, "{page}");
        assert_eq!(formatted(name, &once), once, "second run of {page}");
    }
}

#[test]
fn a_sign_after_a_comment_in_a_condition_stays_an_operator() {
    assert_kept(
        "a.scss",
        &[
            (
                "@if $a/**/ -$b {\n  a {\n    b: 1;\n  }\n}\n",
                "@if $a /**/ - $b {\n  a {\n    b: 1;\n  }\n}\n",
            ),
            (
                "@if ($a/**/ -$b) {\n  a {\n    b: 1;\n  }\n}\n",
                "@if ($a /**/ - $b) {\n  a {\n    b: 1;\n  }\n}\n",
            ),
            (
                "@while $a/**/ +3% {\n  a {\n    b: 1;\n  }\n}\n",
                "@while $a /**/ + 3% {\n  a {\n    b: 1;\n  }\n}\n",
            ),
        ],
    );
}

#[test]
fn a_comment_in_an_extend_keeps_its_selector() {
    for page in [
        "a {\n  &:extend(.e/*c*/all);\n}\n",
        "a {\n  &:extend(.e /*c*/ all);\n}\n",
    ] {
        assert_eq!(formatted("a.less", page), page);
    }
}

#[test]
fn a_comment_before_a_call_in_parens_stays() {
    assert_kept(
        "a.less",
        &[
            (
                "a {\n  c: ( /*c*/ range(3));\n}\n",
                "a {\n  c: (/*c*/ range(3));\n}\n",
            ),
            (
                "a {\n  c: ( // c\n  range(3));\n}\n",
                "a {\n  c: (\n    // c\n    range(3)\n  );\n}\n",
            ),
        ],
    );
}

#[test]
fn the_comma_after_the_only_element_of_an_each_stays() {
    assert_kept(
        "a.scss",
        &[
            (
                "@each $k in a b, {\n  a {\n    b: $k;\n  }\n}\n",
                "@each $k in a b, {\n  a {\n    b: $k;\n  }\n}\n",
            ),
            (
                "@each $k, $v in (k, 1), {\n  a {\n    b: $k;\n  }\n}\n",
                "@each $k, $v in (k, 1), {\n  a {\n    b: $k;\n  }\n}\n",
            ),
        ],
    );
}

#[test]
fn a_name_after_the_parent_selector_or_a_color_stays_glued() {
    assert_kept(
        "a.scss",
        &[
            (
                "a {\n  b: &-calc( 1px - $a);\n}\n",
                "a {\n  b: &-calc(1px - $a);\n}\n",
            ),
            (
                "a {\n  b: +#fff-a#{$b}c + \"s\";\n}\n",
                "a {\n  b: +#fff-a#{$b}c + \"s\";\n}\n",
            ),
        ],
    );
}

#[test]
fn text_around_a_kept_comment_is_still_formatted() {
    assert_kept(
        "a.scss",
        &[
            (
                "a {\n  --z: #{$a // c\n } !important;\n}\n",
                "a {\n  --z: #{$a // c\n } !important;\n}\n",
            ),
            (
                "@supports (--x:url(http://a.b)) {\n  a {\n    b: c;\n  }\n}\n",
                "@supports (--x: url(http://a.b)) {\n  a {\n    b: c;\n  }\n}\n",
            ),
            (
                "a {\n  font: 10%-5%\n    BOLD {\n    size: 1px;\n  }\n}\n",
                "a {\n  font: 10%-5% BOLD {\n    size: 1px;\n  }\n}\n",
            ),
        ],
    );
}

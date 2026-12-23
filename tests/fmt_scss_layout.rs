#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::{assert_matches_prettier, format_stdin};
use std::path::Path;

const PAGES: &[&str] = &[
    "comments_beside_pairs.scss",
    "conditions.scss",
    "comments_beside_items.scss",
    "fonts_and_percentages.scss",
    "percentages_before_operators.scss",
    "interpolated_calls.scss",
    "interpolated_selectors.scss",
    "interpolated_strings_and_media.scss",
    "keyframe_names.css",
    "keyframe_names.less",
    "media_ranges.css",
    "media_ranges.scss",
    "module_configuration.scss",
    "module_members.scss",
    "named_arguments.scss",
    "slashes.css",
    "slashes_and_percentages.scss",
];

const DIFFERENT_FROM_PRETTIER: &[&str] = &[
    "conditions.scss",
    "comments_beside_items.scss",
    "fonts_and_percentages.scss",
    "interpolated_calls.scss",
    "interpolated_selectors.scss",
    "interpolated_strings_and_media.scss",
    "module_configuration.scss",
    "slashes.css",
    "slashes_and_percentages.scss",
];

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/scss-layout")
        .join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

fn rasp(name: &str, input: &str) -> String {
    let program = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let output = format_stdin(program, &["fmt"], name, input);
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{name}: {message}");
    String::from_utf8(output.stdout).expect("the output is text")
}

#[test]
fn style_sheets_are_laid_out_as_expected() {
    for name in PAGES {
        let expected = fixture(&format!("expected/{name}"));
        assert_eq!(rasp(name, &fixture(name)), expected, "{name}");
        assert_eq!(rasp(name, &expected), expected, "{name} a second time");
    }
}

#[test]
fn line_endings_and_a_missing_last_line_do_not_change_the_layout() {
    for name in PAGES {
        let source = fixture(name);
        let expected = fixture(&format!("expected/{name}"));
        assert_eq!(rasp(name, source.trim_end()), expected, "{name}");
        assert_eq!(
            rasp(name, &source.replace('\n', "\r\n")),
            expected,
            "{name} with CRLF"
        );
    }
}

#[test]
fn the_other_style_sheets_are_laid_out_like_prettier() {
    for name in PAGES {
        if !DIFFERENT_FROM_PRETTIER.contains(name) {
            assert_matches_prettier(name, &fixture(name));
        }
    }
}

#[test]
fn a_subtracted_percentage_stays_a_subtraction() {
    assert_eq!(
        rasp(
            "a.scss",
            ".a {\n  b: (1 + 2)-50%;\n  c: f($a)-5%;\n  d: $a + 10%-5%;\n}\n"
        ),
        ".a {\n  b: (1 + 2)-50%;\n  c: f($a)-5%;\n  d: $a + 10%-5%;\n}\n"
    );
}

#[test]
fn a_comment_beside_an_interpolated_media_query_is_kept() {
    let source = "@media screen and #{$b}, /* c */ #{$c} {\n  a {\n    b: c;\n  }\n}\n";
    assert_eq!(rasp("a.scss", source), source);
}

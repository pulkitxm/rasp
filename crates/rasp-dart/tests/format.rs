use rasp_dart::{Error, Options, Version, format, parse};

const SHORT: Version = Version::new(3, 6);
const TALL: Version = Version::new(3, 7);

#[track_caller]
fn formats(language_version: Version, source: &str, expected: &str) {
    let options = Options {
        language_version,
        ..Options::default()
    };
    assert_eq!(format(source, &options).as_deref(), Ok(expected));
    assert_eq!(format(expected, &options).as_deref(), Ok(expected));
}

#[test]
fn an_if_in_a_loop_moves_to_its_own_line_when_the_loop_is_long() {
    formats(
        SHORT,
        "f() {\n  for (int i = min(start, _length - 1); i >= 0; i--) if (this[i] == element) return i;\n  while (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) if (bbbbbbbbbbbbbbbbbbbbbbbbbbbbb) return ccccc;\n  for (;;) if (a) b();\n}\n",
        "f() {\n  for (int i = min(start, _length - 1); i >= 0; i--)\n    if (this[i] == element) return i;\n  while (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa)\n    if (bbbbbbbbbbbbbbbbbbbbbbbbbbbbb) return ccccc;\n  for (;;) if (a) b();\n}\n",
    );
}

#[test]
fn a_formatted_file_keeps_its_byte_order_mark() {
    for version in [SHORT, TALL] {
        formats(version, "\u{feff}var a = 1;\n", "\u{feff}var a = 1;\n");
        formats(version, "\u{feff}var  a = 1;\r\n", "var a = 1;\r\n");
    }
}

#[test]
fn a_byte_order_mark_counts_in_the_position_of_an_error() {
    let offset = |source: &str| match parse(source, &Options::default()) {
        Err(Error::Syntax { offset, .. }) => Some(offset),
        _ => None,
    };
    assert_eq!(offset("var a = ;\n"), Some(8));
    assert_eq!(offset("\u{feff}var a = ;\n"), Some(11));
    assert_eq!(offset("\u{feff}var a = '\n"), offset("___var a = '\n"));
}

#[test]
fn code_between_the_comments_stays_only_in_the_tall_style() {
    let source = "f() {\n  // dart format off\n  var x   = [1,\n   2];\n  // dart format on\n  var   y = 2;\n}\n";
    formats(TALL, source, &source.replace("var   y", "var y"));
    formats(
        SHORT,
        source,
        "f() {\n  // dart format off\n  var x = [1, 2];\n  // dart format on\n  var y = 2;\n}\n",
    );
}

#[test]
fn spaces_after_the_script_line_go_away_only_in_the_short_style() {
    let kept = "#!/usr/bin/env dart\n\nint z = 1;\n";
    formats(SHORT, "#!/usr/bin/env dart  \nint z = 1;\n", kept);
    let spaced = "#!/usr/bin/env dart  \n\nint z = 1;\n";
    formats(TALL, "#!/usr/bin/env dart  \nint z = 1;\n", spaced);
}

#[test]
fn the_first_language_version_comment_counts() {
    let call = "f() {\n  call(aaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbb, ccccccccccccccccccccc);\n}\n";
    let run = |head: &str| format(&format!("{head}{call}"), &Options::default()).unwrap();
    let short = run("// @dart=3.0\n");
    let tall = run("// @dart=3.9\n");
    let body = |text: &str| text.split_once("f()").unwrap().1.to_owned();
    assert_ne!(body(&short), body(&tall));
    assert_eq!(body(&run("// @dart=3.0\n// @dart=3.9\n")), body(&short));
    assert_eq!(body(&run("// @dart=3.9\n// @dart=3.0\n")), body(&tall));
}

#[test]
fn a_comment_that_starts_a_line_of_an_expression_keeps_its_line() {
    for source in [
        "var x =\n    /* c */ b;\n",
        "f() {\n  g(\n    a:\n        /* c */ 2,\n  );\n}\n",
        "typedef X =\n    /* c */ int;\n",
        "f() {\n  a\n      /* c */ .d();\n}\n",
    ] {
        for language_version in [TALL, Version::new(3, 10), Version::LATEST] {
            formats(language_version, source, source);
        }
    }
}

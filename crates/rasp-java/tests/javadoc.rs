use rasp_java::javadoc::{format_javadoc, try_format_javadoc};

const CASES: &str = include_str!("javadoc_cases.txt");

struct Case {
    name: &'static str,
    indent: usize,
    width: usize,
    input: String,
    expected: String,
}

fn cases() -> Vec<Case> {
    let blocks = CASES.strip_prefix("%%%% ").unwrap().split("\n%%%% ");
    blocks
        .map(|block| {
            let (header, body) = block.split_once('\n').unwrap();
            let (input, expected) = body.split_once("\n%%%%==\n").unwrap();
            let mut fields = header.splitn(3, ' ');
            let indent = fields.next().unwrap().parse().unwrap();
            let width = fields.next().unwrap().parse().unwrap();
            let name = fields.next().unwrap();
            Case {
                name,
                indent,
                width,
                input: input.replace('␠', " "),
                expected: expected.trim_end_matches('\n').replace('␠', " "),
            }
        })
        .collect()
}

#[test]
fn formats_like_the_original() {
    let cases = cases();
    assert!(cases.len() >= 38);
    for case in cases {
        let actual = try_format_javadoc(&case.input, case.indent, case.width);
        let actual = actual.as_deref().unwrap_or("(crash)");
        assert_eq!(actual, case.expected, "{}", case.name);
    }
}

#[test]
fn returns_the_input_where_the_original_crashes() {
    for input in [
        "",
        "/",
        "/**",
        "/**/",
        "/** a",
        "// a",
        "/// a\nb",
        "/// >\t- a",
    ] {
        assert!(try_format_javadoc(input, 0, 100).is_err(), "{input}");
        assert_eq!(format_javadoc(input, 0, 100), input);
    }
}

#[test]
fn survives_deep_nesting() {
    for (marker, count) in [
        ("> ", 9000),
        ("- ", 5000),
        ("{@code ", 9000),
        ("<ul><li>", 500),
        ("[", 9000),
    ] {
        let text = marker.repeat(count);
        for input in [format!("/** {text} */"), format!("/// {text}")] {
            let _ = format_javadoc(&input, 0, 100);
        }
    }
}

#[test]
fn accepts_extreme_sizes() {
    let input = "/** Some text. */";
    assert_eq!(format_javadoc(input, 0, usize::MAX), input);
    assert_eq!(
        format_javadoc(input, 5, 0),
        "/**\n      * Some\n      * text.\n      */"
    );
}

#[test]
fn every_prefix_of_every_case_is_accepted() {
    for case in cases() {
        for (end, _) in case.input.char_indices() {
            let head = &case.input[..end];
            for input in [head.to_owned(), format!("{head}*/")] {
                let _ = format_javadoc(&input, case.indent, case.width);
            }
        }
    }
}

#[test]
fn keeps_what_stands_in_a_paragraph_or_item_tag() {
    for (input, expected) in [
        (
            "/**\n * One.</P\n * Two.\n *\n * @param a <code>b</code>\n */",
            "/**\n * One.</P Two.\n *\n * @param a <code>b</code>\n */",
        ),
        (
            "/** a</li id=\"b\"> c</dd e> */",
            "/** a</li id=\"b\"> c</dd e> */",
        ),
        ("/** <p id=\"a\">b</p > c */", "/** <p id=\"a\">b c */"),
        (
            "/** <p One <b>two</b> three */",
            "/** <p One <b>two</b> three */",
        ),
        ("/// a</p b <i>c", "/// a</p b <i>c"),
    ] {
        assert_eq!(format_javadoc(input, 0, 100), expected);
    }
}

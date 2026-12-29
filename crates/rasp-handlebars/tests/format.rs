#![expect(clippy::unwrap_used, reason = "tests stop at the first failure")]

#[path = "../../../tests/support/growth.rs"]
mod growth;

use rasp_handlebars::{Code, Embedded, HandlebarsError, Options, format};
use serde_json::Value;

const CASES: &str = include_str!("cases/prettier.json");
const DEEP_STACK: usize = 16;
const EQUAL: usize = 119;
const REFUSED_BY_BOTH: usize = 33;

type Shape = fn(usize) -> String;

fn plain(text: &str, options: &Options) -> Result<String, HandlebarsError> {
    let code =
        |text: &str| -> String { text.chars().filter(|c| !c.is_ascii_whitespace()).collect() };
    format(text, options, &|_, _, _| None, &|_, before, after| {
        code(before) == code(after)
    })
}

fn default(text: &str) -> Result<String, String> {
    plain(text, &Options::default()).map_err(|error| error.to_string())
}

fn options(case: &Value) -> Options {
    let options = case.get("options").unwrap();
    Options {
        print_width: options
            .get("printWidth")
            .map_or(80, |width| width.as_u64().unwrap().try_into().unwrap()),
        single_quote: options.get("singleQuote") == Some(&Value::Bool(true)),
        ignores_whitespace: options
            .get("htmlWhitespaceSensitivity")
            .is_some_and(|sensitivity| sensitivity == "ignore"),
        ..Options::default()
    }
}

#[test]
fn every_fixture_of_prettier_is_equal() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let (mut equal, mut refused) = (0, 0);
    for case in &cases {
        let text = |key: &str| case.get(key).and_then(Value::as_str);
        let name = text("name").unwrap();
        let input = text("input")
            .unwrap()
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let options = options(case);
        let formatted = plain(&input, &options);
        let Some(expected) = text("without_embedded").or_else(|| text("output")) else {
            assert!(formatted.is_err(), "{name} is not refused");
            refused += 1;
            continue;
        };
        assert_eq!(formatted.as_deref(), Ok(expected), "{name}");
        assert_eq!(
            plain(expected, &options).as_deref(),
            Ok(expected),
            "a second run changed {name}"
        );
        equal += 1;
    }
    assert_eq!((equal, refused), (EQUAL, REFUSED_BY_BOTH));
}

#[test]
fn a_doctype_is_kept() {
    for (text, formatted) in [
        (
            "<!DOCTYPE html>\n<html><body></body></html>",
            "<!DOCTYPE html>\n<html><body></body></html>",
        ),
        (
            "\n\n<!doctype html>\n\n\n<p>a</p>",
            "<!doctype html>\n\n<p>a</p>",
        ),
        (
            "{{! a }}\n<!DOCTYPE html PUBLIC \"-//W3C//DTD\"  \"x\">{{a}}",
            "{{! a }}\n<!DOCTYPE html PUBLIC \"-//W3C//DTD\"  \"x\">{{a}}",
        ),
    ] {
        assert_eq!(default(text).as_deref(), Ok(formatted), "{text}");
    }
}

#[test]
fn a_template_that_would_change_is_refused() {
    for text in [
        "{{true a}}",
        "{{{{raw}}}} {{a}} {{{{/raw}}}}",
        "{{> partial}}",
        "{{#> layout}}a{{/layout}}",
        "{{* decorator}}",
        "{{#a.b}}c{{else a.d}}e{{/a.b}}",
        "<i class=\"a\u{a0}b\"></i>",
        "<i class=\"\u{2028} {{a}}\"></i>",
        "<pre>\n  {{#if a}}\n b\n   {{/if}}</pre><textarea>\n  a\n    b {{c}}\n</textarea>",
        "<textarea>\n  a\n\n\\{{b}}\t\n\n</textarea>",
        "a \\\\{{! b }}{{c}}",
        "<script>\n// a\nvar b = {{c}}\nd()\n</script>",
        "<script>var a = '  {{b}}  c'; // d\n</script>",
        "<!--a",
        "<div",
        "<div>",
        "</div>",
        "<div></p>",
        "{{#if a}}",
        "{{/if}}",
        "{{#if a}}<div>{{/if}}</div>",
        "{{a",
        "{{a 'b}}",
        "<a b={{c}}d></a>",
        "a < b",
        "<![if a]>",
        "{{a.this}}",
        "{{a/../b}}",
    ] {
        let result = format(
            text,
            &Options::default(),
            &|_, _, _| None,
            &|_, one, other| one == other,
        );
        assert!(result.is_err(), "{text} became {result:?}");
    }
}

#[test]
fn an_error_names_its_place() {
    let text = "<p>\n  é {{a b=}}\n</p>";
    let error = plain(text, &Options::default()).unwrap_err();
    assert_eq!(error.position(text), (2, 11), "{error}");
    assert!(!error.is_too_deep);
}

#[test]
fn code_is_given_to_the_caller() {
    let seen = std::cell::RefCell::new(Vec::new());
    let embed = |code: Code, text: &str, level: usize| {
        seen.borrow_mut().push((code, text.to_owned(), level));
        let broken = format!("[{}]", text.trim());
        Some(Embedded {
            flat: (level == 1).then(|| broken.clone()),
            broken,
        })
    };
    let text = "---\na: 1\n---\n<script>b</script><script type=\"module\">c</script>\
                <script src=\"d\">e</script><script type=\"text/template\">f</script>\
                <div><style>g</style><style lang=\"scss\">h</style></div>";
    let formatted = format(text, &Options::default(), &embed, &|_, _, _| false);
    assert_eq!(
        formatted.as_deref(),
        Ok(
            "---\n[a: 1]\n---\n\n<script>\n  [b]\n</script><script type=\"module\">\n  [c]\n\
             </script><script src=\"d\">\n  e\n</script><script type=\"text/template\">\n  f\n</script><div><style>\n    \
             [g]\n  </style><style lang=\"scss\">\n    h\n  </style></div>"
        )
    );
    assert_eq!(
        *seen.borrow(),
        [
            (Code::Yaml, "a: 1".to_owned(), 0),
            (Code::Script { module: false }, "b".to_owned(), 1),
            (Code::Script { module: true }, "c".to_owned(), 1),
            (Code::Style, "g".to_owned(), 2),
        ]
    );
}

fn nested(open: &str, close: &str, levels: usize) -> String {
    format!("{}{}", open.repeat(levels), close.repeat(levels))
}

fn on_a_stack(mebibytes: usize, work: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(mebibytes << 20)
            .spawn_scoped(scope, work)
            .unwrap()
            .join()
            .unwrap();
    });
}

#[test]
fn deep_templates_are_refused_and_never_overflow_the_stack() {
    on_a_stack(DEEP_STACK, deep_templates);
}

fn deep_templates() {
    for (open, close) in [("{{#if a}}", "{{/if}}"), ("<p>", "</p>")] {
        let text = nested(open, close, 1000);
        let formatted = plain(&text, &Options::default()).unwrap();
        assert_eq!(formatted.matches(close).count(), 1000, "{open}");
    }
    let shapes = [
        ("{{#if a}}", "{{/if}}"),
        ("<p>", "</p>"),
        ("{{#if a}}<p>", "</p>{{/if}}"),
    ];
    for (open, close) in shapes {
        for levels in [1001, 200_000] {
            let error = plain(&nested(open, close, levels), &Options::default()).unwrap_err();
            assert!(error.is_too_deep, "{open} {levels}: {error}");
        }
    }
    let calls = format!(
        "{{{{a {}b{}}}}}",
        "(a ".repeat(100_000),
        ")".repeat(100_000)
    );
    let chain = format!(
        "{{{{#if a}}}}{}{{{{/if}}}}",
        "{{else if b}}c".repeat(100_000)
    );
    for text in [
        calls,
        chain,
        "<p>".repeat(200_000),
        "{{#if a}}".repeat(200_000),
    ] {
        let error = plain(&text, &Options::default()).unwrap_err();
        assert!(error.is_too_deep, "{error}");
    }
}

#[test]
fn long_templates_take_time_in_a_straight_line() {
    let shapes: [(&str, Shape); 12] = [
        ("words", |count| "word ".repeat(count)),
        ("elements", |count| {
            "<p class=\"a  b\">a {{b}}</p>\n".repeat(count)
        }),
        ("inline", |count| "<b>a</b>".repeat(count)),
        ("mustaches", |count| "{{a b=(c d)}} ".repeat(count)),
        ("params", |count| {
            format!("{{{{a {}}}}}", "'b' ".repeat(count))
        }),
        ("attributes", |count| {
            format!("<p {}></p>", "a=\"b\" ".repeat(count))
        }),
        ("blocks", |count| {
            "{{#if a}}b{{else}}c{{/if}}\n".repeat(count)
        }),
        ("comments", |count| "{{!-- a --}}<!-- b -->".repeat(count)),
        ("braces", |count| "\\{{a} \\\\ &amp; ".repeat(count)),
        ("blank", |count| "\n \t".repeat(count)),
        ("unclosed", |count| "{{!-- a -- }} ".repeat(count)),
        ("class", |count| {
            format!("<p class=\"{}\"></p>", "a {{b}} ".repeat(count))
        }),
    ];
    for (name, make) in shapes {
        growth::in_a_straight_line(name, 16_000, make, |text| {
            drop(plain(text, &Options::default()));
        });
    }
}

use rasp_java::{Options, Style, format};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn sources() -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = std::fs::read_dir(fixtures())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect();
    files.sort();
    files
}

fn message(source: &str) -> (u32, String) {
    let error = format(source, &Options::default()).unwrap_err();
    (error.offset, error.message)
}

#[test]
fn prints_what_google_java_format_prints() {
    let sources = sources();
    assert!(sources.len() >= 10, "{}", sources.len());
    for (name, source) in sources {
        for (style, folder) in [(Style::Google, "google"), (Style::Aosp, "aosp")] {
            let options = Options {
                style,
                ..Options::default()
            };
            let expected = std::fs::read_to_string(fixtures().join(folder).join(&name)).unwrap();
            let actual = format(&source, &options).unwrap();
            assert_eq!(actual, expected, "{name} in {folder} style");
            assert_eq!(format(&actual, &options).unwrap(), expected, "{name} again");
        }
    }
}

#[test]
fn settles_where_google_java_format_does_not() {
    let source = "class A {\n  // a comment\n}\n";
    assert_eq!(format(source, &Options::default()).unwrap(), source);
    let string = "a ".repeat(60);
    let source = format!("class A {{\n  String s = f(\"{string}\");\n}}\n");
    let options = Options {
        style: Style::Aosp,
        ..Options::default()
    };
    let once = format(&source, &options).unwrap();
    assert_eq!(format(&once, &options).unwrap(), once);
    let doc = "/**\n * {@code\n * a\n *\n * b\n * <pre>c</pre>\n * }\n */\nclass A {}\n";
    let once = format(doc, &Options::default()).unwrap();
    assert_eq!(format(&once, &Options::default()).unwrap(), once);
}

#[test]
fn refuses_what_it_cannot_format_safely() {
    assert_eq!(message("class A { int x = ; }").0, 18);
    let (_, separated) = message("import a.B;\n/* c */\nimport a.A;\nclass C { A a; B b; }\n");
    assert!(separated.contains("a comment separates the imports"));
    let (_, escaped) = message("class A { int \\u0061; }");
    assert!(escaped.contains("unicode escapes"), "{escaped}");
}

#[test]
fn every_prefix_of_a_file_formats_or_fails_cleanly() {
    for (name, source) in sources() {
        for (end, _) in source.char_indices().step_by(7) {
            let head = &source[..end];
            if let Ok(once) = format(head, &Options::default()) {
                assert_eq!(
                    format(&once, &Options::default()).as_ref(),
                    Ok(&once),
                    "{name} cut at {end}"
                );
            }
        }
    }
}

#[test]
fn deeply_nested_code_does_not_overflow_the_stack() {
    for (open, close) in [("(", ")"), ("f(", ")"), ("a ? b : ", ""), ("() -> ", "")] {
        let source = format!(
            "class A {{ Object x = {}1{}; }}",
            open.repeat(5000),
            close.repeat(5000)
        );
        drop(format(&source, &Options::default()));
    }
}

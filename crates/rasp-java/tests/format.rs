use rasp_java::{Options, Style, format, format_once};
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
fn follows_the_switches_of_google_java_format() {
    let source = "import b.B;\nimport java.util.List;\nimport a.A;\n\nclass C {\n  A a;;\n  B b;\n  List<A> all = combined(firstArgument, secondArgument, thirdArgument);\n}\n";
    let same = Options::default();
    let expected = "import a.A;\nimport b.B;\nimport java.util.List;\n\nclass C {\n  A a;\n  B b;\n  List<A> all = combined(firstArgument, secondArgument, thirdArgument);\n}\n";
    assert_eq!(format(source, &same).unwrap(), expected);
    let kept = Options {
        cleanup: false,
        ..same
    };
    let with_semicolon = expected.replace("A a;", "A a;\n  ;");
    assert_eq!(format(source, &kept).unwrap(), with_semicolon);
    let narrow = Options {
        max_width: 60,
        ..same
    };
    let broken = expected.replace("all = combined(", "all =\n      combined(\n          ");
    assert_eq!(format(source, &narrow).unwrap(), broken);
    let aosp = Options {
        style: Style::Aosp,
        ..same
    };
    let google_imports = Options {
        import_style: Some(Style::Google),
        ..aosp
    };
    let grouped = "import a.A;\n\nimport b.B;\n\nimport java.util.List;\n\n";
    assert!(format(source, &aosp).unwrap().starts_with(grouped));
    let formatted = format(source, &google_imports).unwrap();
    assert!(formatted.starts_with("import a.A;\nimport b.B;\nimport java.util.List;\n\n"));
    assert!(formatted.contains("\n    B b;\n"));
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
        for (end, _) in source.char_indices().step_by(29) {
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
fn deep_and_long_code_does_not_overflow_the_stack() {
    let nested = |(open, close): (&str, &str), depth: usize| {
        let (open, close) = (open.repeat(depth), close.repeat(depth));
        format!("class A {{ Object x = {open}1{close}; }}")
    };
    let long = |start: &str, link: &str| {
        let links = link.repeat(4_000);
        format!("class A {{ void f() {{ {start}{links}; }} }}")
    };
    let mut sources = vec![
        long("x = 1", " + 1"),
        long("x = \"a\"", " + \"a\""),
        long("x = a", " && b || c"),
        long("a()", ".b()"),
        long("a", ".b"),
        long("a", "[0]"),
        long("if (a) b()", "; else if (a) b()"),
    ];
    for shape in [("(", ")"), ("f(", ")"), ("a ? b : ", ""), ("() -> ", "")] {
        sources.extend([nested(shape, 60), nested(shape, 5_000)]);
    }
    let worker = std::thread::Builder::new().stack_size(64 << 20);
    let run = move || {
        for source in sources {
            let head: String = source.chars().take(60).collect();
            if let Ok(once) = format_once(&source, &Options::default()) {
                assert!(once.len() > source.len() / 2, "{head}");
            } else {
                assert!(source.len() < 100_000, "{head}");
            }
        }
    };
    worker.spawn(run).unwrap().join().unwrap();
}

#[test]
fn keeps_the_comments_that_move_with_an_import() {
    let source =
        "package p;\n\nimport q.B; // second\n// first\nimport q.A;\n\nclass T extends A<B> {}\n";
    let expected =
        "package p;\n\nimport q.A;\nimport q.B; // second\n\n// first\n\nclass T extends A<B> {}\n";
    assert_eq!(format(source, &Options::default()).unwrap(), expected);
}

#[test]
fn a_long_comment_after_an_import_stays_on_its_line() {
    let long = "a comment that is much too long for the line it is on";
    let source = format!(
        "package a;\n\nimport java.io.File;\nimport org.acme.first.second.third.fourth.Reader; // {long}\nimport org.acme.zoo.Writer;\n\nclass A {{\n  File a;\n  Reader b;\n  Writer c;\n}}\n"
    );
    for style in [Style::Google, Style::Aosp] {
        let options = Options {
            style,
            ..Options::default()
        };
        let formatted = format(&source, &options).unwrap();
        assert!(
            formatted.contains(&format!("Reader; // {long}\n")),
            "{formatted}"
        );
        assert_eq!(format(&formatted, &options).as_ref(), Ok(&formatted));
    }
}

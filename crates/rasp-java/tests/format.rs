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
fn a_line_comment_is_wrapped_inside_a_tag() {
    let tags = [
        "<br />",
        "<p class=\"a\">",
        "</li >",
        "<dd id=\"a\" title=\"b c\">",
    ];
    for (tag, width) in tags
        .iter()
        .flat_map(|tag| (70..110).map(move |at| (tag, at)))
    {
        let text = format!("{} {tag} end", "x".repeat(width));
        for source in [
            format!("package a;/// {text}\n"),
            format!("package a;// {text}\n"),
            format!("class C {{\n  // {text}\n  int a;\n}}\n"),
            format!("class C {{\n  int a;\n  /// {text}\n}}\n"),
        ] {
            for style in [Style::Google, Style::Aosp] {
                let options = Options {
                    style,
                    ..Options::default()
                };
                let once = format(&source, &options).expect(&source);
                let words = |text: &str| text.replace(['/', ' ', '\n'], "");
                assert_eq!(words(&once), words(&source));
                assert_eq!(format(&once, &options).unwrap(), once);
            }
        }
    }
}

#[test]
fn a_doc_comment_that_would_lose_the_use_of_an_import_stays_as_it_is() {
    let source = "import util.Executor;import orgorgapache.IndexWriterConfig;// javadocs\r \nimport lucene.Similarity;/**\r \n *   <li>Setting a custom scoring model: {@link IndexSearcher#setSimilarity(Similarity)}\r \n *   <li>Parallel per-segment search: {@link IndexSearcher#IndexSearcher(IndexReader, Executor)}\r \n *       search you may want to also {@link\r \n *       IndexWriterConfig#setMergedSegmentWarmer(IndexWriter.IndexReaderWarmer)} to warm newly\r \n */class SearcherFactory{newSearcher(IndexReader reader,IndexReader previousReader){}}";
    for style in [Style::Google, Style::Aosp] {
        let options = Options {
            style,
            ..Options::default()
        };
        let once = format(source, &options).unwrap();
        for kept in [
            "import orgorgapache.IndexWriterConfig; // javadocs",
            "import util.Executor;",
            " *   <li>Setting a custom",
        ] {
            assert!(once.contains(kept), "{kept} {once:?}");
        }
        assert_eq!(format(&once, &options).unwrap(), once);
    }
}

#[test]
fn refuses_what_it_cannot_format_safely() {
    assert_eq!(message("class A { int x = ; }").0, 18);
    let (_, separated) = message("import a.B;\n/* c */\nimport a.A;\nclass C { A a; B b; }\n");
    assert!(separated.contains("a comment separates the imports"));
    for source in [
        "import a./* c */B;\nclass C {}\n",
        "import a./* c */B;\nclass C { B b; }\n",
    ] {
        let (offset, inside) = message(source);
        assert_eq!(offset, 9, "{source}");
        assert!(inside.contains("an import with a comment"), "{inside}");
    }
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
fn an_import_never_ends_up_in_the_comment_at_the_end_of_the_file() {
    for end in ["", "\n"] {
        let source = format!("@B @C package p;\nimport q.C;\nimport q.B; // k{end}");
        let formatted = format(&source, &Options::default()).unwrap();
        assert!(
            formatted.ends_with("import q.B; // k\nimport q.C;\n"),
            "{formatted}"
        );
    }
}

#[test]
fn a_class_of_java_lang_stays_imported_beside_a_star_import_that_may_hide_it() {
    let after = |imports: &str| {
        let source = format!("package p;\n\n{imports}\nclass A {{\n  Module m;\n}}\n");
        format(&source, &Options::default()).unwrap()
    };
    for other in [
        "import q.*;",
        "import static q.Q.*;",
        "import module q.r;",
        "import javaparser.*;",
    ] {
        let formatted = after(&format!("import java.lang.Module;\n{other}\n"));
        assert!(formatted.contains("import java.lang.Module;"), "{other}");
        let unused = after(&format!("import java.lang.Record;\n{other}\n"));
        assert!(!unused.contains("java.lang"), "{other}");
        let star = after(&format!("import java.lang.*;\n{other}\n"));
        assert!(!star.contains("java.lang"), "{other}");
    }
    for other in ["", "import java.util.*;\n", "import module java.sql;\n"] {
        let formatted = after(&format!("import java.lang.Module;\n{other}"));
        assert!(!formatted.contains("java.lang"), "{other}");
    }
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

#[test]
fn comments_with_other_blanks_and_open_fences_are_formatted() {
    for blank in [
        "\u{a0}", "\u{2007}", "\u{202f}", "\u{3000}", "\u{2003}", "\u{85}",
    ] {
        let source = format!("class A {{\n  // \u{30b3}{blank}\n  int  a;\n}}\n");
        assert_eq!(
            format(&source, &Options::default()).as_deref(),
            Ok("class A {\n  // \u{30b3}\n  int a;\n}\n"),
            "{blank:?}"
        );
    }
    let open = "class A {\n  /// text\n  ///\n  /// ```\n  /// code\n  int  a;\n}\n";
    assert_eq!(
        format(open, &Options::default()).as_deref(),
        Ok("class A {\n  /// text\n  ///\n  /// ```\n  /// code\n  /// ```\n  int a;\n}\n")
    );
}

#[test]
fn doc_comments_and_strings_that_repeat_take_little_time() {
    let started = std::time::Instant::now();
    for tag in ["<a b=\"{@return ", "<a b=\"{@link B ", "<!-- "] {
        let doc = tag.repeat(300);
        let source = format!("import a.B;\n\n/** {doc} */\nclass A {{}}\n");
        assert!(format_once(&source, &Options::default()).is_ok(), "{tag}");
    }
    let deep = "{@link B ".repeat(100_000);
    let source = format!("import a.B;\n\n/** {deep} */\nclass A {{}}\n");
    assert_eq!(
        message(&source),
        (13, "the code is nested too deeply".to_owned())
    );
    let piece = format!("\"{}\"", "word ".repeat(18));
    let strings = vec![piece; 320].join(" + ");
    let source = format!("class A {{\n  Object x = {strings};\n}}\n");
    let wrapped = format_once(&source, &Options::default()).unwrap();
    assert!(wrapped.lines().all(|line| line.len() <= 100));
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

#[test]
fn a_form_feed_on_the_last_line_keeps_the_file() {
    for (source, wanted) in [
        ("enum A{}\n\u{c}", "enum A {}\n"),
        ("enum A{}\n\u{c}\n", "enum A {}\n"),
        ("enum A{}\n\n \u{c}\n\u{c}", "enum A {}\n"),
        ("/*\n * About it.\n */\n\u{c}", "/*\n * About it.\n */\n"),
        (
            "class A{int  a;}\n// end\n\u{c}\n",
            "class A {\n  int a;\n}\n// end\n",
        ),
    ] {
        assert_eq!(
            format(source, &Options::default()).as_deref(),
            Ok(wanted),
            "{source:?}"
        );
    }
}

#[test]
fn a_comment_after_a_markdown_comment_keeps_its_angle_brackets() {
    for source in [
        "package a; /// md *x*\nimport b.Unused; // from A < B > to C\n",
        "package a; /// md *x*\nimport b.Unused; // from A < B > to C\nclass D {}\n",
        "import b.Used; /// x > y\nimport a.Other; // p > q\nclass D { Used a; Other b; }\n",
        "class D {\n  /// about\n  ;\n  // from A < B > to C\n  int  a;\n}\n",
    ] {
        for style in [Style::Google, Style::Aosp] {
            let options = Options {
                style,
                ..Options::default()
            };
            let formatted = format(source, &options).unwrap();
            let count = |text: &str| text.matches('>').count();
            assert_eq!(count(&formatted), count(source), "{formatted}");
            assert_eq!(format(&formatted, &options).as_ref(), Ok(&formatted));
        }
    }
}

#[test]
fn imports_change_places_above_a_doc_comment_that_breaks_at_a_tag() {
    let doc = "/**\n * Allow a set of {@link Dialect} to be supported by any statement of the query in\n * <code>org.acme.checker.DialectChecker</code> from the checker module.\n */\n";
    let source = format!(
        "import static java.a.RUNTIME; // ...\nimport static org.b.CUBRID; // ...non-sealed\n\n{doc}@A(RUNTIME)\ninterface Allow {{\n  D value() default CUBRID;\n}}\n"
    );
    for (style, first, second) in [
        (
            Style::Google,
            "RUNTIME; // ...\n",
            "CUBRID; // ...non-sealed\n",
        ),
        (
            Style::Aosp,
            "CUBRID; // ...non-sealed\n",
            "RUNTIME; // ...\n",
        ),
    ] {
        let options = Options {
            style,
            ..Options::default()
        };
        let formatted = format(&source, &options).unwrap();
        assert!(formatted.contains("<code>\n"), "{formatted}");
        let (first, second) = (formatted.find(first), formatted.find(second));
        assert!(first.is_some() && first < second, "{formatted}");
        assert_eq!(format(&formatted, &options).as_ref(), Ok(&formatted));
    }
}

#[test]
fn a_layout_that_goes_in_a_circle_settles_on_one_of_its_forms() {
    let long = "name_that_pushes_the_line_over_the_limit_of_the_style_by_a_few_more_letters";
    for source in [
        format!("class A{{{{{{if(trace(z).isOne{long}()){{}}}}}}{{}}}}"),
        "class DSTU4145PointEncoder{{{if(trace(z).isOnea_very_long_identifier_that_pushes_the_line_over_the_limit_of_the_style()){}}}{}}".to_owned(),
        "class DESParameters{DESParameters(byte[]key){super();{bytesbytes[i]=(byte)((0xfe)|((((b>>1)^(b>>2)^(b>>3)^/*\n*/(b>>4)^(b>>5)^(b>>6)^(b>>7))^0x01)));}}}".to_owned(),
    ] {
        for style in [Style::Google, Style::Aosp] {
            let options = Options {
                style,
                ..Options::default()
            };
            let formatted = format(&source, &options).unwrap();
            assert_eq!(format(&formatted, &options).as_ref(), Ok(&formatted));
            let mut other = formatted.clone();
            for _ in 0..3 {
                other = format_once(&other, &options).unwrap();
                assert_eq!(format(&other, &options).as_ref(), Ok(&formatted));
            }
        }
    }
}

#[test]
fn a_member_of_an_integer_is_named_as_an_error() {
    assert_eq!(
        message("class A { int a = 4 .SIZE; }"),
        (20, "an integer has no members".to_owned())
    );
    for fine in ["4L.b", "4f.b", "(4).b", "a[4].b", "4. + b", ".4 + b"] {
        let source = format!("class A {{ int a = {fine}; }}");
        assert!(format(&source, &Options::default()).is_ok(), "{fine}");
    }
}

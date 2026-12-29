#![cfg(all(feature = "js", feature = "markup"))]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const CASES: &str = include_str!("../crates/rasp-handlebars/tests/cases/prettier.json");
const EQUAL: usize = 119;
const REFUSED_BY_BOTH: usize = 33;

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (name, text) in files {
        write(&root, name, text);
    }
    (dir, root)
}

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap()
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .env("RASP_NO_CACHE", "1")
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn through_stdin(root: &Path, name: &str, text: &str) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", name])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(text.as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
    )
}

fn formatted(config: &str, text: &str) -> String {
    let (_dir, root) = project(&[(".prettierrc", config), ("a.hbs", text)]);
    let output = rasp(&root, &["fmt", "a.hbs"]);
    assert_eq!(output.status.code(), Some(0), "{text}: {}", said(&output));
    read(&root, "a.hbs")
}

fn refused(text: &str) -> String {
    let (_dir, root) = project(&[("a.hbs", text)]);
    let output = rasp(&root, &["fmt", "a.hbs"]);
    assert_eq!(output.status.code(), Some(2), "{text}: {}", said(&output));
    assert_eq!(read(&root, "a.hbs"), text, "a refused file was written");
    let said = said(&output);
    assert!(said.contains("a.hbs"), "{said}");
    said
}

#[test]
fn every_fixture_of_prettier_is_equal() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let (_dir, root) = project(&[]);
    let mut wanted = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        let text = |key: &str| case.get(key).and_then(Value::as_str);
        let input = text("input").unwrap();
        let name = format!("{index}/a.hbs");
        write(&root, &name, input);
        let options = case.get("options").unwrap().to_string();
        write(&root, &format!("{index}/.prettierrc"), &options);
        wanted.push((name, input, text("output"), text("name").unwrap()));
    }
    let first = rasp(&root, &["fmt", "."]);
    assert_eq!(first.status.code(), Some(2), "{}", said(&first));
    let (mut equal, mut refused) = (0, 0);
    for (name, input, output, title) in &wanted {
        if let Some(output) = output {
            assert_eq!(&read(&root, name), output, "{title}");
            equal += 1;
        } else {
            assert_eq!(&read(&root, name), input, "{title}");
            let failed = format!("failed {name} ");
            assert!(
                said(&first).contains(&failed),
                "{title} is not named as failed: {}",
                said(&first)
            );
            std::fs::remove_file(root.join(name)).unwrap();
            refused += 1;
        }
    }
    assert_eq!((equal, refused), (EQUAL, REFUSED_BY_BOTH), "the counts");
    let listed = rasp(&root, &["fmt", "-l", "."]);
    assert!(listed.stdout.is_empty(), "{}", said(&listed));
}

const MESSY: &str = "<div   class=\"a  b\">{{#if   x}}{{y  z='q'}}{{/if}}</div>\n";
const TIDY: &str = "<div class=\"a b\">{{#if x}}{{y z=\"q\"}}{{/if}}</div>";

#[test]
fn both_extensions_are_formatted_checked_and_read_from_standard_input() {
    let (_dir, root) = project(&[("a.hbs", MESSY), ("b.handlebars", MESSY), ("ok.hbs", TIDY)]);
    let check = rasp(&root, &["fmt", "--check", "."]);
    assert_eq!(check.status.code(), Some(1), "{}", said(&check));
    assert!(said(&check).contains("a.hbs"), "{}", said(&check));
    assert!(said(&check).contains("b.handlebars"), "{}", said(&check));
    assert!(!said(&check).contains("ok.hbs"), "{}", said(&check));
    assert_eq!(read(&root, "a.hbs"), MESSY, "--check wrote a file");
    assert_eq!(
        through_stdin(&root, "x/c.hbs", MESSY),
        (Some(0), TIDY.to_owned())
    );
    assert_eq!(
        through_stdin(&root, "c.handlebars", MESSY),
        (Some(0), TIDY.to_owned())
    );
    assert_eq!(rasp(&root, &["fmt", "."]).status.code(), Some(0));
    assert_eq!(read(&root, "a.hbs"), TIDY);
    assert_eq!(read(&root, "b.handlebars"), TIDY);
    let check = rasp(&root, &["fmt", "--check", "."]);
    assert_eq!(check.status.code(), Some(0), "{}", said(&check));
}

#[test]
fn the_options_of_prettier_are_followed() {
    let text = "<p title=\"it\">{{foo \"a\" bar=\"b\" longer=\"cccccccccccccc\"}}</p>\n";
    for (config, output) in [
        (
            "{}",
            "<p title=\"it\">{{foo \"a\" bar=\"b\" longer=\"cccccccccccccc\"}}</p>",
        ),
        (
            "{\"singleQuote\": true}",
            "<p title='it'>{{foo 'a' bar='b' longer='cccccccccccccc'}}</p>",
        ),
        (
            "{\"printWidth\": 40}",
            "<p title=\"it\">{{foo\n    \"a\"\n    bar=\"b\"\n    longer=\"cccccccccccccc\"\n  }}</p>",
        ),
        (
            "{\"printWidth\": 40, \"tabWidth\": 4}",
            "<p title=\"it\">{{foo\n        \"a\"\n        bar=\"b\"\n        longer=\"cccccccccccccc\"\n    }}</p>",
        ),
        (
            "{\"printWidth\": 40, \"useTabs\": true, \"endOfLine\": \"crlf\"}",
            "<p title=\"it\">{{foo\r\n\t\t\"a\"\r\n\t\tbar=\"b\"\r\n\t\tlonger=\"cccccccccccccc\"\r\n\t}}</p>",
        ),
    ] {
        assert_eq!(formatted(config, text), output, "{config}");
    }
}

#[test]
fn line_endings_and_a_byte_order_mark_follow_prettier() {
    let text = "\u{feff}<p>\r\n{{a}}</p>\r\n\r\n\r\n<b>c</b>\r\n";
    assert_eq!(
        formatted("{}", text),
        "\u{feff}<p>\n  {{a}}</p>\n\n<b>c</b>"
    );
    assert_eq!(
        formatted("{\"endOfLine\": \"auto\"}", text),
        "\u{feff}<p>\r\n  {{a}}</p>\r\n\r\n<b>c</b>"
    );
}

#[test]
fn the_glimmer_parser_and_other_parsers_can_be_chosen() {
    let config = r#"{"overrides": [
        {"files": "*.html", "options": {"parser": "glimmer"}},
        {"files": "page.hbs", "options": {"parser": "html"}},
        {"files": "*.handlebars", "options": {"parser": "glimmer", "singleQuote": true}}
    ]}"#;
    let (_dir, root) = project(&[
        (".prettierrc", config),
        ("a.html", MESSY),
        ("page.hbs", "<p   title='a'>b</p><br>\n"),
        ("b.handlebars", MESSY),
    ]);
    let output = rasp(&root, &["fmt", "."]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(read(&root, "a.html"), TIDY);
    assert_eq!(
        read(&root, "page.hbs"),
        "<p title=\"a\">b</p>\n<br />\n",
        "the html parser"
    );
    assert_eq!(read(&root, "b.handlebars"), TIDY.replace('"', "'"));
}

#[test]
fn ignored_templates_stay_as_written() {
    let (_dir, root) = project(&[
        (".prettierignore", "skipped/\n"),
        ("skipped/a.hbs", MESSY),
        (
            "a.hbs",
            "<p>\n  {{! prettier-ignore }}\n  <i   a = 'b'  />\n  <b   c = 'd'  />\n</p>",
        ),
    ]);
    let output = rasp(&root, &["fmt", "."]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(read(&root, "skipped/a.hbs"), MESSY);
    assert_eq!(
        read(&root, "a.hbs"),
        "<p>\n  {{! prettier-ignore }}\n  <i   a = 'b'  />\n  <b c=\"d\" />\n</p>"
    );
}

#[test]
fn scripts_styles_and_front_matter_are_formatted() {
    let text = "---\na:   1\n---\n<!DOCTYPE html>\n<script>let a = [b,c]</script>\n\
                <style>a{ color:red }</style>\n<script src=\"a.js\">  </script>";
    let output = "---\na: 1\n---\n\n<!DOCTYPE html>\n<script>\n  let a = [b, c];\n</script>\n\
                  <style>\n  a {\n    color: red;\n  }\n</style>\n<script src=\"a.js\"></script>";
    assert_eq!(formatted("{}", text), output);
    let off = "---\na:   1\n---\n\n<!DOCTYPE html>\n<script>\n  let a = [b,c]\n</script>\n\
               <style>\n  a{ color:red }\n</style>\n<script src=\"a.js\"></script>";
    assert_eq!(
        formatted("{\"embeddedLanguageFormatting\": \"off\"}", text),
        off
    );
}

#[test]
fn code_that_does_not_parse_stays_as_written_and_is_named() {
    let (_dir, root) = project(&[("a.hbs", "<b   >c</b>\n<script>\n  let = ;\n</script>")]);
    let output = rasp(&root, &["fmt", "a.hbs"]);
    let said = said(&output);
    assert!(
        said.contains("a.hbs holds code that does not parse"),
        "{said}"
    );
    assert_eq!(
        read(&root, "a.hbs"),
        "<b>c</b>\n<script>\n  let = ;\n</script>"
    );
}

#[test]
fn a_script_with_mustaches_is_formatted_only_when_its_code_stays_the_same() {
    for (text, output) in [
        (
            "<script>\n  var a =   \"{{b}}\";\n  c( {{d}} );\n</script>",
            "<script>\n  var a = \"{{b}}\"; c(\n  {{d}}\n  );\n</script>",
        ),
        (
            "<style>a{ color:  {{b}} ; }</style>",
            "<style>a{ color: {{b}} ; }</style>",
        ),
    ] {
        assert_eq!(formatted("{}", text), output, "{text}");
    }
    for text in [
        "<script>\n  // a\n  var b = {{c}}\n</script>",
        "<script>\n  a()\n  b({{c}})\n</script>",
        "<script>a('  {{b}}')</script>",
        "<script>\n  let a = `\n      {{b}}`\n</script>",
        "<style>a::before{ content: \"  {{b}}\" }</style>",
    ] {
        let said = refused(text);
        assert!(said.contains("would change the code"), "{text}: {said}");
    }
}

#[test]
fn a_file_that_does_not_parse_or_would_change_is_named_and_not_written() {
    for (text, reason) in [
        ("<div>\n", "line 1, column 1: Unclosed element `div`"),
        ("{{#if a}}b{{/unless}}", "if doesn't match unless"),
        ("{{true a}}", "cannot be called with arguments"),
        ("<textarea>\n  a\n    {{b}}\n</textarea>", "white space"),
    ] {
        let said = refused(text);
        assert!(said.contains(reason), "{text}: {said}");
    }
}

#[test]
fn a_deep_template_is_refused_with_the_limit() {
    let text = format!("{}{}", "<p>".repeat(100_000), "</p>".repeat(100_000));
    let said = refused(&text);
    assert!(said.contains("levels deep, too deep to format"), "{said}");
}

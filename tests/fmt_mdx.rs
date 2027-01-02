#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

#[path = "support/work.rs"]
mod work;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fmt-mdx");

const OPTIONS: &[&str] = &[
    "{}",
    r#"{"singleQuote":true,"semi":false,"proseWrap":"always","printWidth":40}"#,
    r#"{"tabWidth":4,"useTabs":true,"proseWrap":"never"}"#,
];

fn prettier() -> PathBuf {
    if let Some(path) = std::env::var_os("RASP_PARITY_PRETTIER") {
        return PathBuf::from(path);
    }
    let names: &[&str] = if cfg!(windows) {
        &["prettier.cmd", "prettier.exe"]
    } else {
        &["prettier"]
    };
    std::env::var_os("PATH")
        .map_or_default(|paths| {
            std::env::split_paths(&paths)
                .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
                .collect::<Vec<_>>()
        })
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("prettier must be installed to run the parity tests"))
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn rasp(dir: &Path, args: &[&str]) -> Output {
    work::output(
        20,
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .args(args)
            .current_dir(dir)
            .env("NO_COLOR", "1"),
    )
}

fn rasp_stdin(dir: &Path, args: &[&str], text: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .args(args)
        .args(["--stdin-filepath", "page.mdx"])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn both(output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    format!("{stdout}{stderr}")
}

fn formatted_with(config: &str, text: &str) -> String {
    let dir = project(&[(".prettierrc", config), ("page.mdx", text)]);
    let output = rasp(dir.path(), &["page.mdx"]);
    assert_eq!(output.status.code(), Some(0), "{}", both(&output));
    assert!(
        !both(&output).contains("left unformatted"),
        "{}",
        both(&output)
    );
    let once = std::fs::read_to_string(dir.path().join("page.mdx")).unwrap();
    let again = rasp(dir.path(), &["--no-cache", "--check", "page.mdx"]);
    assert_eq!(again.status.code(), Some(0), "second run: {once}");
    once
}

fn formatted(text: &str) -> String {
    formatted_with("{}", text)
}

fn is_unread(reason: &str) -> bool {
    [
        "MDX cannot read it",
        "its front matter does not end",
        "the MDX parser failed on it",
    ]
    .iter()
    .any(|start| reason.starts_with(start))
}

fn assert_kept(text: &str, reason: &str) {
    assert_kept_with("{}", text, reason);
}

fn assert_kept_with(config: &str, text: &str, reason: &str) {
    let dir = project(&[(".prettierrc", config), ("page.mdx", text)]);
    let written = if is_unread(reason) { 2 } else { 0 };
    for (args, code, end) in [
        (&["page.mdx"][..], written, "so it was left unformatted"),
        (
            &["--no-cache", "page.mdx"],
            written,
            "so it was left unformatted",
        ),
        (&["--check", "page.mdx"], 2, "so it was not checked"),
    ] {
        let output = rasp(dir.path(), args);
        let shown = both(&output);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {shown}");
        assert!(
            shown.contains("page.mdx")
                && shown.contains("is not safe to format")
                && shown.contains(reason)
                && shown.contains(end),
            "{args:?}: {shown}"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("page.mdx")).unwrap(),
            text,
            "{args:?}"
        );
    }
}

fn mdx_fixtures() -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = std::fs::read_dir(FIXTURES)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().into_string().unwrap(),
                std::fs::read_to_string(entry.path())
                    .unwrap()
                    .replace("\r\n", "\n"),
            )
        })
        .collect();
    files.sort();
    assert!(files.len() > 10, "the fixtures are missing");
    files
}

#[test]
fn every_construct_is_formatted_like_prettier() {
    let fixtures = mdx_fixtures();
    for options in OPTIONS {
        let mut files: Vec<(&str, &str)> = fixtures
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
            .collect();
        files.push((".prettierrc", options));
        let expected = project(&files);
        let output = Command::new(prettier())
            .args(["--write", "."])
            .current_dir(expected.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "prettier: {}", both(&output));
        let found = project(&files);
        let output = rasp(found.path(), &[]);
        assert_eq!(output.status.code(), Some(0), "{}", both(&output));
        for (name, source) in &fixtures {
            let read = |dir: &Path| std::fs::read_to_string(dir.join(name)).unwrap();
            let prettier = read(expected.path()).replace(
                "\n:::note A directive. :::\n",
                "\n:::note\nA directive.\n:::\n",
            );
            assert_ne!(&prettier, source, "{name} should change");
            assert_eq!(read(found.path()), prettier, "{name} with {options}");
        }
        let again = rasp(found.path(), &["--no-cache", "--check"]);
        assert_eq!(again.status.code(), Some(0), "second run: {}", both(&again));
    }
}

#[test]
fn check_reports_an_unformatted_mdx_file() {
    let dir = project(&[("page.mdx", "#   Title\n\n* one\n* two\n")]);
    let output = rasp(dir.path(), &["--check"]);
    assert_eq!(output.status.code(), Some(1), "{}", both(&output));
    assert!(both(&output).contains("page.mdx"), "{}", both(&output));
}

#[test]
fn jsx_that_reads_differently_once_formatted_stays_as_written() {
    assert_eq!(
        formatted(
            "<Trans>Hello <Name/>, you have {count} new messages, and some more words to wrap.</Trans>\n\n<Card   title='One'/>\n\n*  item\n"
        ),
        "<Trans>Hello <Name/>, you have {count} new messages, and some more words to wrap.</Trans>\n\n<Card title=\"One\" />\n\n- item\n"
    );
}

#[test]
fn an_explicit_space_between_elements_is_kept() {
    assert_eq!(
        formatted("<kbd>Ctrl</kbd>{\" \"}\n<kbd>C</kbd>\n"),
        "<kbd>Ctrl</kbd>{\" \"}<kbd>C</kbd>\n"
    );
}

#[test]
fn formatting_adds_no_space_at_the_edge_of_an_element() {
    let source = "<div>\n    <div class=\"placeholder\"> <img nozoom=\"\" src=\"https://example.com/a.png\" /> </div>\n    <p>text</p>\n</div>\n";
    assert!(!formatted(source).contains("{\" \"}"));
    let source = "<center>\n    **[<Icon/> text](https://example.com)**\n</center>\n";
    assert!(!formatted(source).contains("[\n"));
    let source = "a <b>c</b> [ d](https://example.com)\n";
    assert_eq!(formatted(source), source);
}

#[test]
fn a_comment_over_several_lines_is_kept() {
    let text = "#  Title\n\n{/*\n  first *line*\n  second_line_\n*/}\n\ntext\n";
    for wrap in ["always", "never", "preserve"] {
        assert_eq!(
            formatted_with(&format!("{{\"proseWrap\":\"{wrap}\"}}"), text),
            text.replace("#  Title", "# Title")
        );
    }
}

#[test]
fn elements_side_by_side_are_formatted_with_a_comment_over_several_lines_in_their_code() {
    let printed = formatted("<Foo a={1 /* x\n y */}   /><Bar   b=\"1\" />\n");
    assert!(
        printed.contains("<Bar b=\"1\" />") && printed.contains("/* x\n y */"),
        "{printed}"
    );
}

#[test]
fn a_file_that_would_read_differently_is_left_alone() {
    let reason = "formatting it would change what MDX reads";
    assert_kept("#   Title\n\n*Astro**\n", reason);
}

#[test]
fn a_file_that_would_read_differently_is_named_with_the_line() {
    let text = "---\ntitle: A\n---\n\n#   Title\n\nplain\n\nthe prefix *shop_v2_* is gone\n";
    assert_kept(text, "would change what MDX reads at line 9");
}

#[test]
fn code_keeps_every_character_of_its_strings_and_templates() {
    for text in [
        "export const code = `\nfirst   line\n\n    indented  _x_ *y*\n`;\n",
        "export const code = `a\n\n\n\n# b\n\n- c\n`;\n\ntext\n",
        "import a from \"a\";\n\nexport const b = {\n  c: `x\n\n  y`,\n};\n\ntext\n",
        "<CodeBlock\n  code={`\nfirst   line\n\n    indented  _x_\n`}\n/>\n\ntext\n",
        "<Tabs>\n<Tab code={`\na\n\n  b\n`}>\n\ntext\n\n</Tab>\n</Tabs>\n",
        "{t(\"a  b\")}\n",
        "{t('a  b')}\n",
        "{`a  _b_\n\n  c`}\n",
        "Hello {t(\"a  b\")} and {`c   d`}\n",
        "Hello {a * b * c} and {a_b_c}\n",
        "{a * b * c}\n",
        "{list.map((item) => {\n  const a = 1;\n\n  return <li key={item}>{item  }</li>;\n})}\n",
        "{/a  b/.test(c)}\n",
        "a {\"}  {\"} b\n",
        "{\"\u{e9}  \u{1f600}  \u{4e2d}\"} \u{4e2d}\u{6587}\n",
    ] {
        assert_eq!(
            formatted(&format!("#   Title\n\n{text}")),
            format!("# Title\n\n{text}")
        );
    }
}

#[test]
fn an_element_whose_lines_count_keeps_them() {
    let words = "one two three four five six seven eight nine ten eleven twelve thirteen";
    for (open, close) in [
        ("<pre>", "</pre>"),
        ("<CodeBlock lang=\"sh\">", "</CodeBlock>"),
        ("<Terminal>", "</Terminal>"),
        ("<p className=\"whitespace-pre-line\">", "</p>"),
        ("<p style={{ whiteSpace: \"pre\" }}>", "</p>"),
    ] {
        let block = format!("{open}\n  {words}\n  {words}   a\n{close}\n");
        assert_eq!(
            formatted(&format!("*  a\n\n{block}")),
            format!("- a\n\n{block}")
        );
    }
    let block = format!("<p>\n  a\n  {words} {words}\n</p>\n");
    assert_ne!(formatted(&block), block);
}

#[test]
fn a_line_break_beside_chinese_text_adds_no_space() {
    let text = "\u{4f60}".repeat(30);
    let source = format!("<Callout>\n  {text} <code>a</code>\u{ff0c}{text} b\n</Callout>\n");
    assert!(formatted(&source).contains("</code>\u{ff0c}"));
    let line = format!("{text}\n{text}\n");
    assert_eq!(formatted_with("proseWrap: never\n", &line), line);
}

#[test]
fn text_with_many_angle_brackets_is_not_deep() {
    let text = "# a\n\n".to_owned() + &"see < prefix >/< name >\n\n".repeat(1100);
    let dir = project(&[("page.mdx", &text)]);
    let output = rasp(dir.path(), &["page.mdx"]);
    assert_eq!(output.status.code(), Some(0), "{}", both(&output));
}

#[test]
fn an_expression_is_not_wrapped_like_prose() {
    let source =
        "{ items.map(item=><Item key={item.id} {...item}/>) }\n\n{\n  a ? <A/> : <B/>\n}\n";
    for wrap in ["always", "never", "preserve"] {
        assert_eq!(
            formatted_with(
                &format!("{{\"printWidth\":30,\"proseWrap\":\"{wrap}\"}}"),
                &format!("*  a\n\n{source}")
            ),
            format!("- a\n\n{}", source.replace("\n  a", "\na"))
        );
    }
}

#[test]
fn code_with_windows_line_endings_keeps_its_strings() {
    let text = "#  T\r\n\r\nexport const a = `x\r\n\r\n  y  z`\r\n\r\n{t('a  b')}\r\n";
    assert_eq!(
        formatted(text),
        "# T\n\nexport const a = `x\n\n  y  z`;\n\n{t('a  b')}\n"
    );
    assert_eq!(
        formatted_with("endOfLine: crlf\n", text),
        "# T\r\n\r\nexport const a = `x\r\n\r\n  y  z`;\r\n\r\n{t('a  b')}\r\n"
    );
}

#[test]
fn text_in_an_attribute_keeps_its_spaces() {
    assert_eq!(
        formatted("*  a\n\n<B x={t(\"c  d\")}   y='e  f' />\n"),
        "- a\n\n<B x={t(\"c  d\")} y=\"e  f\" />\n"
    );
    let inline = "Hello <B x={t(\"c  d\")} y='e  f'>y</B>\n";
    assert_eq!(
        formatted(&format!("*  a\n\n{inline}")),
        format!("- a\n\n{inline}")
    );
}

#[test]
fn a_file_mdx_cannot_read_is_left_alone() {
    assert_kept(
        "#   Title\n\n<Note>\n\ntext\n",
        "MDX cannot read it: line 5",
    );
    assert_kept(
        "---\ntitle: x\n\n#   Title\n",
        "its front matter does not end",
    );
}

#[test]
fn a_file_that_crashes_the_mdx_parser_is_left_alone() {
    let text = "* ```\n1. a\n";
    assert_kept(text, "the MDX parser failed on it");
    let dir = project(&[("page.mdx", text), ("other.mdx", "*  a\n")]);
    let output = rasp(dir.path(), &[]);
    assert_eq!(output.status.code(), Some(2), "{}", both(&output));
    assert!(!both(&output).contains("panicked"), "{}", both(&output));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("other.mdx")).unwrap(),
        "- a\n"
    );
}

#[test]
fn stdin_prints_a_kept_file_unchanged() {
    let dir = project(&[]);
    let output = rasp_stdin(dir.path(), &[], "#   Title\n");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "# Title\n");
    let text = "#   Title\n\n<Note>\n\ntext\n";
    let output = rasp_stdin(dir.path(), &[], text);
    assert_eq!(output.status.code(), Some(2), "{}", both(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout), text);
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("so it was left unformatted"),
        "{}",
        both(&output)
    );
}

#[test]
fn a_range_in_a_list_formats_the_whole_list() {
    let dir = project(&[("page.mdx", "#   Title\n\n* a\n* b\n")]);
    let output = rasp(dir.path(), &["--range", "1-1", "page.mdx"]);
    assert_eq!(output.status.code(), Some(0), "{}", both(&output));
    let read = || std::fs::read_to_string(dir.path().join("page.mdx")).unwrap();
    assert_eq!(read(), "# Title\n\n* a\n* b\n");
    let output = rasp(dir.path(), &["--range", "3-3", "page.mdx"]);
    assert_eq!(output.status.code(), Some(0), "{}", both(&output));
    assert_eq!(read(), "# Title\n\n- a\n- b\n");
}

#[test]
fn require_pragma_reads_both_comment_styles() {
    let config = r#"{"requirePragma":true}"#;
    for head in [
        "{/* @format */}",
        "<!-- @prettier -->",
        "---\ntitle: x\n---\n\n{/* @prettier */}",
    ] {
        assert_eq!(
            formatted_with(config, &format!("{head}\n\n*  a\n")),
            format!("{head}\n\n- a\n")
        );
    }
    for text in ["*  a\n", "{/* format */}\n\n*  a\n"] {
        let dir = project(&[(".prettierrc", config), ("page.mdx", text)]);
        let output = rasp(dir.path(), &["page.mdx"]);
        assert_eq!(output.status.code(), Some(0), "{}", both(&output));
        let reason = "warning: page.mdx has no `@format` comment, which `requirePragma` asks for";
        assert!(both(&output).contains(reason), "{}", both(&output));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("page.mdx")).unwrap(),
            text
        );
    }
}

#[test]
fn a_list_stays_as_tight_or_loose_as_mdx_reads_it() {
    for (source, expected) in [
        ("* a\n  \n* b\n", "- a\n\n- b\n"),
        (
            "* a\n\n    * b\n    \n    * c\n\n* d\n",
            "- a\n\n  - b\n\n  - c\n\n- d\n",
        ),
        ("* a\n  * b\n\n    c\n* d\n", "- a\n  - b\n\n    c\n- d\n"),
        (
            "* a\n  ```sh\n  x\n\n  y\n  ```\n* b\n",
            "- a\n  ```sh\n  x\n\n  y\n  ```\n- b\n",
        ),
        ("* a\n* b\n\n  c\n* d\n", "- a\n- b\n\n  c\n\n- d\n"),
        ("* a\n* b\n\n* c\n", "- a\n- b\n\n- c\n"),
        ("> * a\n>\n> * b\n", "> - a\n>\n> - b\n"),
        ("* a\n* b\n\n\ntext\n", "- a\n- b\n\ntext\n"),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}

#[test]
fn a_loose_list_with_a_tag_stays_loose() {
    for text in [
        "- <pre>\n\n  {a}\n\n  </pre>\n- b\n",
        "1. a\n1. <pre>\n\n   {b}\n   </pre>\n",
    ] {
        assert_eq!(formatted(text), text, "{text:?}");
    }
}

#[test]
fn a_line_that_holds_only_a_tag_ends_the_list_above_it() {
    for (source, expected) in [
        (
            "<Steps>\n\n1. a\n\n2. b\n</Steps>\n",
            "<Steps>\n\n1. a\n\n2. b\n\n</Steps>\n",
        ),
        (
            "- a\n\n- b\n<Tab\n  name=\"x\"\n/>\n\ntext\n",
            "- a\n\n- b\n\n<Tab name=\"x\" />\n\ntext\n",
        ),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}

#[test]
fn code_and_lists_directly_below_a_tag_stay_whole() {
    for (source, expected) in [
        (
            "<Tab>\n  <Item>\n  ```sh\n  a\n\n  # b\n  c\n  ```\n  </Item>\n</Tab>\n",
            "<Tab>\n  <Item>\n\n```sh\na\n\n# b\nc\n```\n\n  </Item>\n</Tab>\n",
        ),
        (
            "#   Title\n\n<Note>\n  ```js\n  a\n\n  b\n  ```\n</Note>\n",
            "# Title\n\n<Note>\n\n```js\na;\n\nb;\n```\n\n</Note>\n",
        ),
        (
            "<Steps>\n1. a\n\n   - b\n\n2. c\n\n</Steps>\n",
            "<Steps>\n\n1. a\n\n   - b\n\n2. c\n\n</Steps>\n",
        ),
        (
            "<Tree>\n- a\n  - b\n</Tree>\n",
            "<Tree>\n- a\n  - b\n</Tree>\n",
        ),
        (
            "<Tab>\n```sh\na\n```\n</Tab>\n",
            "<Tab>\n```sh\na\n```\n</Tab>\n",
        ),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}

#[test]
fn the_opening_line_of_code_is_kept_as_written() {
    for line in [
        "```txt /f\\(.*\\)/ {1}",
        "```txt title=\"a &amp; b\"",
        "```txt title=\"a\" ",
    ] {
        let text = format!("{line}\nx\n```\n");
        assert_eq!(
            formatted(&format!("*  a\n\n{text}")),
            format!("- a\n\n{text}"),
            "{line:?}"
        );
    }
    assert_eq!(formatted("```txt \nx\n```\n"), "```txt\nx\n```\n");
}

#[test]
fn a_tag_directly_below_a_nested_list_stays_on_its_line() {
    let tag = format!("<B src=\"{}\" alt=\"c\" width=\"d\" />", "a".repeat(80));
    let text = format!("- a\n  1. b\n     c\n  {tag}\n");
    assert_eq!(formatted(&text), text);
}

#[test]
fn a_numbered_list_behind_tabs_below_a_tag_stays_a_list() {
    let line = "word ".repeat(12);
    let text = format!("<A>\n\t1. {line}b\n\t2. {line}c\n</A>\n");
    assert_eq!(formatted(&text), text);
}

#[test]
fn a_marker_beside_an_emoji_stays_as_written() {
    for text in [
        "\u{1f642}_e_ x\n",
        "\u{1f642}*e* x\n",
        "x _e_\u{1f642}\n",
        "x*\u{1f642}*x\n",
    ] {
        let printed = formatted(text);
        for mark in ["_e_", "*e*", "*\u{1f642}*"] {
            assert_eq!(
                printed.contains(mark),
                text.contains(mark),
                "{text:?} {printed:?}"
            );
        }
    }
    assert_eq!(formatted("a *\u{1f642} b* c\n"), "a _\u{1f642} b_ c\n");
}

#[test]
fn code_that_reads_differently_once_formatted_stays_alone() {
    for (text, expected) in [
        (
            "export const a = b && (c && d)\n",
            "export const a = b && c && d;\n",
        ),
        (
            "export const a = html`<p   >a</p>`\n\n*  a\n",
            "export const a = html`<p   >a</p>`\n\n- a\n",
        ),
        (
            "export const a = /* GraphQL */ `{a   b}`\n\nexport const b  =  1\n",
            "export const a = /* GraphQL */ `{a   b}`\n\nexport const b = 1;\n",
        ),
    ] {
        assert_eq!(formatted(text), expected, "{text:?}");
    }
}

#[test]
fn an_expression_below_a_line_of_text_stays_whole() {
    for text in [
        "Items:\n{items.map((item) => (\n<li key={item}>{item}</li>\n))}\n",
        "text a\n{/* one\n  - two\n  <p>\n*/}\n",
    ] {
        assert_eq!(formatted(&text.replace("text a", "text  a")), text);
    }
}

#[test]
fn code_in_a_list_keeps_a_tab_that_stands_for_more_than_the_indent() {
    assert_kept(
        "1. Run:\n   ```sh\n\tnpm i\n   ```\n",
        "change what MDX reads",
    );
    assert_eq!(
        formatted("*  Run:\n\n   ```sh\n   npm i\n   \tx\n   ```\n"),
        "- Run:\n\n  ```sh\n  npm i\n  \tx\n  ```\n"
    );
}

#[test]
fn text_below_a_table_wraps_into_no_new_row() {
    assert_kept_with(
        r#"{"proseWrap":"always","printWidth":24}"#,
        "* a | b\n  -|-\n  `c` two three four five six seven\n",
        "change what MDX reads",
    );
}

#[test]
fn a_closing_tag_below_a_list_ends_up_outside_of_its_last_item() {
    for (item, printed) in [("  - ", "- "), ("  1. ", "1. ")] {
        let text = format!("<Tabs>\n  <Tab>\n\n{item}one   two\n\n   </Tab>\n</Tabs>\n");
        let expected = format!("<Tabs>\n  <Tab>\n\n{printed}one two\n\n</Tab>\n</Tabs>\n");
        assert_eq!(formatted(&text), expected);
        assert_eq!(formatted(&expected), expected);
    }
}

#[test]
fn an_item_with_a_wide_marker_is_formatted() {
    assert_eq!(
        formatted("*      a\n  b\n*      c\n"),
        "-      a\n  b\n-      c\n"
    );
}

#[test]
fn a_code_block_that_starts_a_list_item_ends_where_mdx_ends_it() {
    for text in [
        "1. ```bash\n   npm i\n   ```\n2. Then run it\n:::tip\nUse it.\n:::\n",
        "- ```bash\n  npm i\n  ```\n\n:::note\n> a\n:::\n\n* a\n",
    ] {
        assert_kept(text, "change what MDX reads");
    }
    for text in [
        "1. ```bash\n   npm i\n   ```\n\n## Next {#next}\n",
        ":::tip\n\n1. ```bash\n   npm i\n   ```\n\n:::\n",
        ":::tip\n\n````md\n> ```js\n> a;\n> ```\n````\n\n:::\n\n## Next {#next}\n",
    ] {
        assert_eq!(
            formatted(&format!("*  x\n\n{text}")),
            format!("- x\n\n{text}")
        );
    }
}

#[test]
fn code_that_breaks_only_behind_the_indent_of_its_list_is_formatted() {
    let object = "{ name: 'Avatar', val: 'https://astro-pure.example.org/favicon/favicon.ico' }";
    let text = format!("- a\n\n  ```ts\n  x = [{object}]\n  ```\n");
    let expected = "\
- a

  ```ts
  x = [
    {
      name: \"Avatar\",
      val: \"https://astro-pure.example.org/favicon/favicon.ico\",
    },
  ];
  ```
";
    assert_eq!(formatted(&text), expected);
    assert_eq!(formatted(expected), expected);
}

#[test]
fn a_quoted_fence_does_not_end_the_code_block_around_it() {
    let code = "md\n> ```js\n> a;\n> ```\n";
    assert_eq!(
        formatted(&format!(
            "```{code}```\n\n:::note\n\n## Next {{#next}}\n\n:::\n"
        )),
        format!("````{code}````\n\n:::note\n\n## Next {{#next}}\n\n:::\n")
    );
}

#[test]
fn a_code_block_that_is_left_open_ends_with_its_list_item() {
    assert_eq!(
        formatted("- ```sh\n  npm i\n\n## Next {#next}\n"),
        "- ```sh\n  npm i\n  ```\n\n## Next {#next}\n"
    );
}

#[test]
fn code_in_three_backticks_within_a_line_opens_no_code_block() {
    assert_eq!(
        formatted(":::note\n\n```npm i``` installs it.\n\n:::\n"),
        ":::note\n\n`npm i` installs it.\n\n:::\n"
    );
}

#[test]
fn a_brace_in_an_attribute_of_an_admonition_is_text() {
    let text = ":::note[Title]{#my-id data-x=\"{y}\"}\n\nText\n\n:::\n";
    assert_eq!(
        formatted(&format!("*  x\n\n{text}")),
        format!("- x\n\n{text}")
    );
}

#[test]
fn the_attributes_of_a_directive_beside_an_element_are_no_code() {
    for text in [
        "<Icon />\n::youtube{id=\"abc\"}\n",
        "<Icon /> a :b[c d]{d=\"1\"} x\n",
        "<p>:b{d=\"1\"}</p>\n",
        "<p>:b[c [d] e]{x=\"1\"}</p>\n",
    ] {
        assert_eq!(
            formatted(&format!("*  x\n\n{text}")),
            format!("- x\n\n{text}")
        );
    }
    assert_eq!(formatted("<Icon />  a: {b+1}\n"), "<Icon /> a: {b + 1}\n");
    assert_eq!(
        formatted("*  x\n\n<p>\n  see port:80{\n    a+b\n  } y\n</p>\n")
            .lines()
            .next(),
        Some("- x")
    );
}

#[test]
fn a_lone_plus_below_a_line_break_is_no_list() {
    assert_kept("*  x\n\na  \n+\n", "change what MDX reads");
    assert_kept("1.  x\n+\n", "change what MDX reads");
    assert_eq!(formatted("*  x\n\n+\n"), "- x\n\n*\n");
}

#[test]
fn an_export_with_many_blank_lines_is_read_quickly() {
    let templates = "  `a\n\nb`,\n".repeat(1000);
    let text = format!("export const a = [\n{templates}];\n\n*  a\n");
    assert!(formatted(&text).ends_with("];\n\n- a\n"));
}

#[test]
fn a_word_with_an_underscore_starts_no_emphasis() {
    for (text, expected) in [
        (
            "Set MAX_SIZE and *restart* it.\n",
            "Set MAX_SIZE and _restart_ it.\n",
        ),
        ("x a_b c _f g_ d\n", "x a_b c _f g_ d\n"),
    ] {
        assert_eq!(formatted(text), expected);
    }
}

#[test]
fn templates_keep_the_tabs_that_indent_them() {
    let code = "\t<Code>{`\n\ta\n\t\tb\n\t`}</Code>\n";
    for text in [code.to_owned(), format!("<Tabs>\n\n{code}\n</Tabs>\n")] {
        assert_eq!(
            formatted(&format!("{text}\n*  a\n")),
            format!("{text}\n- a\n")
        );
    }
}

#[test]
fn a_line_directly_below_a_table_or_a_quote_stays_where_mdx_reads_it() {
    for text in [
        "| a | b |\n|-|-|\n| 1 | 2 |\n**Note** text\n",
        "| a | b |\n|-|-|\n| 1 | 2 |\n`x` text\n",
        "> a\n> =\ntext\n",
    ] {
        assert_kept(text, "formatting it would change what MDX reads");
    }
}

#[test]
fn a_heading_keeps_its_hashes() {
    for text in ["# # #\n", "# a # #\n", "## a \\#\n", "# a#\n"] {
        assert_eq!(formatted(text), text);
    }
    assert_eq!(formatted("# a #\n"), "# a\n");
}

#[test]
fn a_file_mdx_cannot_read_is_named_even_when_nothing_would_change() {
    for text in [
        "<A>\n\n- x\n",
        "{\n",
        "</b>\n",
        "<b>x\n",
        "# {a b}\n",
        "# a\n\n{x",
        "export const a = (\n",
    ] {
        assert_kept(text, "MDX cannot read it");
    }
}

#[test]
fn a_lone_marker_between_words_changes_nothing() {
    for text in ["x _ a _ b z\n", "Name: _ Age: _ ok\n", "[x _ y _ z](u)\n"] {
        assert_eq!(formatted(text), text);
    }
    assert_eq!(formatted("x * y * z\n"), "x \\* y \\* z\n");
}

#[test]
fn tabs_outside_of_templates_do_not_count() {
    for (text, expected) in [
        (
            "a\tb\n\n<M>{ `\nabc\n` }</M>\n",
            "a b\n\n<M>{`\nabc\n`}</M>\n",
        ),
        (
            "<A>\n\t<B c={`x`}\n\t\td={1} />\n</A>\n\n*  x\n",
            "<A>\n  <B c={`x`} d={1} />\n</A>\n\n- x\n",
        ),
        (
            "<A>\n\t<B\n\t\tc={`a ${\n\t\t\tx ? 'b' : 'c'\n\t\t}`}\n\t\td={ 1}\n\t/>\n</A>\n",
            "<A>\n  <B c={`a ${x ? \"b\" : \"c\"}`} d={1} />\n</A>\n",
        ),
    ] {
        assert_eq!(formatted(text), expected);
    }
}

#[test]
fn a_tag_or_an_expression_directly_below_a_table_is_no_row() {
    for below in ["<br/>", "{x}", "<!-- end -->"] {
        let text = format!("| a | b |\n|-|-|\n| 1 | 2 |\n{below}\n\n*  x\n");
        let printed = formatted(&text);
        assert!(printed.ends_with("\n\n- x\n"), "{printed}");
    }
}

#[test]
fn a_large_table_in_an_attribute_is_read_quickly() {
    let rows = "  { id: 1, name: 'item 1', tags: { a: 1 } },\n".repeat(5000);
    let printed = formatted(&format!(
        "a {{'{{'}} b {{\"}}\"}}\n\n<Table data={{[\n{rows}]}} />\n\n*  x\n"
    ));
    assert!(printed.starts_with("a {'{'} b {\"}\"}\n"));
    assert!(printed.ends_with("\n\n- x\n"));
}

#[test]
fn admonitions_and_alerts_keep_their_lines_at_any_wrap() {
    for wrap in ["always", "never", "preserve"] {
        let config = format!("{{\"proseWrap\":\"{wrap}\",\"printWidth\":24}}");
        for text in [
            ":::note\nHello.\n:::\n",
            ":::note A title that is longer than a line\nHello _you_.\n:::\n",
            "Above.\n:::tip\nHello.\n:::\n",
            "::: warning\nHello.\n:::\n",
            ":::note\n\n- a\n- b\n  :::\n",
            "> [!NOTE]\n> text one\n> two\n",
            "- > [!TIP]\n  > text\n\n  :::note\n  Hello.\n  :::\n",
        ] {
            assert_eq!(formatted_with(&config, text), text, "{wrap}");
        }
        assert_eq!(
            formatted_with(&config, "*  x\n\n:::note\n- a\n- b\n:::\n"),
            "- x\n\n:::note\n\n- a\n- b\n  :::\n",
            "{wrap}"
        );
    }
    let wrapped = formatted_with(
        r#"{"proseWrap":"always","printWidth":20}"#,
        "Three words and a ::: here.\n",
    );
    assert!(!wrapped.contains("\n:::"), "{wrapped}");
    let joined = formatted_with(r#"{"proseWrap":"never"}"#, "[![a](b)](c)\ntext\n");
    assert_eq!(joined, "[![a](b)](c) text\n");
}

#[test]
fn an_admonition_that_would_move_or_break_leaves_the_file_alone() {
    for text in [
        "*  x\n\n:::note\n> a\n:::\n",
        "*  x\n\n:::note\n\nHello\n\n:::\n---\n",
        "*  x\n\n:::note\n---\nHello\n:::\n",
        "- one\n- two\n:::note\nHello.\n:::\n",
        "1. a\n   - b\n   :::note\n   c\n   :::\n",
        "- :::note\n  a\n:::\n",
        "- :::note\n  a\nb\n  :::\n",
        "- :::note\n  :::\n:::\n",
        "*  x\n\n  - a\n   :::note\n",
        "*  x\n\n:::note\n\n+\n     :::\n",
        "- :::note\n  a\n<b>x</b> y\n",
        "-\n  :::note Title\n  x\n  :::\n",
        ":::tip *Title\nx*\n:::\n",
        "> :::note\n> a\nb\n> :::\n",
        "<Tabs>\n  :::note\n\n  ```yaml\n  a:\n    b: c\n  ```\n\n  :::\n</Tabs>\n",
        "[^1]: a\n:::note\nb\n:::\n",
        "- > a\n\n  :::note\n  b\n  :::\nc\n",
        "<Tabs>\n  :::note\n\n  ```js\n  if (a) {\n    b();\n  }\n  ```\n\n  :::\n</Tabs>\n",
        "<div>\n :::note\n\n ```yaml\n a:\n   b: c\n ```\n\n :::\n</div>\n",
        "<Tabs>\n  :::note\n\n  text[^1]\n\n  [^1]: foot\n  :::\n</Tabs>\n",
        "x  y\n\n   :::note\n1. b\n\n\tc\n",
        "<Tabs>\n  :::note\n\n  - a\n    - b\n\n  :::\n</Tabs>\n",
        "> <Tabs>\n>   :::note\n>\n>   ```yaml\n>   a:\n>     b: c\n>   ```\n>   :::\n> </Tabs>\n",
    ] {
        assert_kept(text, "change what MDX reads");
    }
    for (text, reason) in [
        (
            "*  x\n\n:::note\n```js\nx\n:::\n",
            "MDX cannot read it: an admonition ends inside of a code block",
        ),
        (
            "-\t  a\n    - b\n",
            "MDX cannot read it: a list or a footnote is not in line with the block",
        ),
    ] {
        assert_kept(text, reason);
    }
}

#[test]
fn html_code_with_comments_is_formatted() {
    let code = "```html\n<div>\n    <!-- a -->\n\n    <!-- b -->\n</div>\n```\n";
    let expected = "```html\n<div>\n  <!-- a -->\n\n  <!-- b -->\n</div>\n```\n";
    assert_eq!(formatted(code), expected);
    let around = |code: &str| format!(":::note\n\n{code}\n:::\n");
    assert_eq!(formatted(&around(code)), around(expected));
}

#[test]
fn an_admonition_that_stays_in_its_block_is_formatted() {
    for (config, text, expected) in [
        (
            "{\"tabWidth\":4}",
            "1. Step\n\n   :::note\n   Hello\n   :::\n",
            "1. Step\n\n    :::note\n    Hello\n    :::\n",
        ),
        (
            "{}",
            "9. a\n9. b\n\n   :::note\n   hi\n   :::\n",
            "9. a\n10. b\n\n    :::note\n    hi\n    :::\n",
        ),
        (
            "{}",
            ">>:::note\n>>a\n>>:::\n",
            "> > :::note\n> > a\n> > :::\n",
        ),
        (
            "{}",
            ":::note\n\n1. a\n   - b\n:::\n",
            ":::note\n\n1. a\n   - b\n     :::\n",
        ),
        (
            "{}",
            ":::note\n\n| a | b |\n|--|--|\n| 1 | 2 |\n:::\n",
            ":::note\n\n| a   | b   |\n| --- | --- |\n| 1   | 2   |\n\n:::\n",
        ),
        (
            "{}",
            ":::note{.a #b}\n*  x\n:::\n",
            ":::note{.a #b}\n\n- x\n  :::\n",
        ),
        (
            "{}",
            ":::note See [a](  b ) *c*\nd\n:::\n",
            ":::note See [a](b) _c_\nd\n:::\n",
        ),
        (
            "{\"proseWrap\":\"never\"}",
            ":::note\n2. a\n+ b\n:::\n",
            ":::note\n2. a\n\n- b\n  :::\n",
        ),
        ("{\"proseWrap\":\"never\"}", "[!a](b)\nc\n", "[!a](b) c\n"),
        (
            "{}",
            "  [^1]: foot\n\n    :::note\n    a\n    :::\n",
            "[^1]: foot\n\n    :::note\n    a\n    :::\n",
        ),
        (
            "{}",
            "- > a\nb *c*\n\n  :::note\n  x\n  :::\n",
            "- > a\n  > b _c_\n\n  :::note\n  x\n  :::\n",
        ),
        (
            "{}",
            "- a\nb *c*\n\n  :::note\n  x\n  :::\n",
            "- a\n  b _c_\n\n  :::note\n  x\n  :::\n",
        ),
        (
            "{}",
            "<Tabs>\n  :::note\n\n  Hello\n\n  - a\n\n  - b\n\n  :::\n</Tabs>\n",
            "<Tabs>\n  :::note\n\nHello\n\n- a\n\n- b\n\n:::\n\n</Tabs>\n",
        ),
        (
            "{}",
            "<Tabs>\n  <TabItem>\n    :::note\n\n    ```yaml\n    a:\n      b: c\n    ```\n\n    :::\n  </TabItem>\n</Tabs>\n",
            "<Tabs>\n  <TabItem>\n    :::note\n\n    ```yaml\n    a:\n      b: c\n    ```\n\n    :::\n\n  </TabItem>\n</Tabs>\n",
        ),
    ] {
        assert_eq!(formatted_with(config, text), expected);
    }
}

#[test]
fn a_heading_id_of_docusaurus_is_read_as_text() {
    assert_eq!(
        formatted("#   Install   {#install}\n\n##  \\{#a}\n\n*  b\n"),
        "# Install {#install}\n\n## \\{#a}\n\n- b\n"
    );
    assert_eq!(
        formatted("*  b\n\n```scss\n#main {#{$prop}: red}\n```\n"),
        "- b\n\n```scss\n#main {\n  #{$prop}: red;\n}\n```\n"
    );
    assert_kept("Text {#install}\n", "MDX cannot read it");
}

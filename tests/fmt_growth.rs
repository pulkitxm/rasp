#![cfg(feature = "js")]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[path = "support/effort.rs"]
mod effort;

const MOST_WORK: Duration = Duration::from_secs(90);

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        std::fs::write(root.join(rel), text).unwrap();
    }
    (dir, root)
}

fn repeated(count: usize, item: impl Fn(usize) -> String) -> String {
    (0..count).map(item).collect()
}

fn assert_formats_in_time(name: &str, text: &str) {
    let (_dir, root) = project(&[(name, text)]);
    let formatted = finish_in_time(&root, name, &["fmt", "."]);
    assert!(formatted.0, "{name}: {}", formatted.1);
    let after = std::fs::read_to_string(root.join(name)).unwrap();
    let content = |text: &str| -> usize { text.bytes().filter(u8::is_ascii_alphanumeric).count() };
    assert_eq!(content(&after), content(text), "{name} lost or gained text");
    let checked = finish_in_time(&root, name, &["fmt", "--check", "."]);
    assert!(checked.0, "{name}: {}", checked.1);
}

fn finish_in_time(root: &Path, name: &str, args: &[&str]) -> (bool, String) {
    let log = std::fs::File::create(root.join(".git/log")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .env("RASP_NO_CACHE", "1")
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log.try_clone().unwrap()))
        .stderr(Stdio::from(log))
        .spawn()
        .unwrap();
    let status = effort::end_of(&mut child, MOST_WORK).unwrap_or_else(|endless| {
        panic!(
            "rasp {} does not end on {name}: {endless:?}",
            args.join(" ")
        )
    });
    let printed = std::fs::read(root.join(".git/log")).unwrap();
    (
        status.success(),
        String::from_utf8_lossy(&printed).into_owned(),
    )
}

#[test]
fn long_json_formats_in_linear_time() {
    let objects = repeated(20_000, |at| format!("{{\"id\":{at},\"v\":[1,2,{at}]}},"));
    assert_formats_in_time("objects.json", &format!("[{objects}null]"));
    let numbers = repeated(200_000, |at| format!("{at},"));
    assert_formats_in_time("numbers.json", &format!("[{numbers}0]"));
    let text = "word \\n ".repeat(500_000);
    assert_formats_in_time("text.json", &format!("{{\"a\":\"{text}\"}}"));
}

#[test]
fn long_go_formats_in_linear_time() {
    let links = repeated(40_000, |at| format!(".b{at}(1)"));
    assert_formats_in_time("chain.go", &format!("package a\n\nvar x = a{links}\n"));
    let items = repeated(100_000, |at| format!("{at},"));
    assert_formats_in_time(
        "list.go",
        &format!("package a\n\nvar x = []int{{{items}}}\n"),
    );
    let runs = repeated(40_000, |at| format!("\t\"m{at}b\" // c\n\t\"m{at}a\"\n\n"));
    assert_formats_in_time("imports.go", &format!("package a\n\nimport (\n{runs})\n"));
}

#[test]
fn many_signed_numbers_on_one_line_format_in_linear_time() {
    let calls = repeated(120_000, |_| "f(- 1px),".to_owned());
    assert_formats_in_time("calls.scss", &format!("$list: {calls} 2;\n"));
    let rules = repeated(60_000, |_| "a{b:- 3px;c:1 / - 2}".to_owned());
    assert_formats_in_time("rules.scss", &rules);
    let comments = "/* c */ ".repeat(120_000);
    assert_formats_in_time("comments.scss", &format!("$half: - 1 {comments}/ 2;\n"));
}

#[test]
fn many_lines_of_c_comments_format_in_linear_time() {
    let lines = repeated(60_000, |at| format!("// c{at}\n"));
    assert_formats_in_time("comments.c", &format!("{lines}int a;\n"));
}

#[test]
fn unclosed_brackets_of_styles_are_named_at_once() {
    for (name, unit) in [
        ("values.scss", "a{b:-"),
        ("arguments.less", ".a(@b: c("),
        ("strings.less", "@a: a('b,"),
    ] {
        let (_dir, root) = project(&[(name, &unit.repeat(401))]);
        let (formatted, printed) = finish_in_time(&root, name, &["fmt", "."]);
        assert!(!formatted, "{name}: {printed}");
        assert!(
            printed.contains("this bracket is never closed"),
            "{name}: {printed}"
        );
    }
}

#[test]
fn a_bracket_that_only_a_comment_or_a_text_closes_is_named_at_once() {
    for unit in ["/*)*/(", "')'("] {
        let text = format!("a{{b:{}", unit.repeat(401));
        let (_dir, root) = project(&[("values.scss", &text)]);
        let (formatted, printed) = finish_in_time(&root, "values.scss", &["fmt", "."]);
        assert!(!formatted, "{unit}: {printed}");
        assert!(
            printed.contains("this bracket is never closed"),
            "{unit}: {printed}"
        );
    }
}

#[test]
fn many_open_braces_of_a_fluid_template_are_paired_once() {
    let open = "{a ".repeat(120_000);
    assert_formats_in_time(
        "a.html",
        &format!("<f:section name=\"b\">\n  <p>{open}</p>\n</f:section>\n"),
    );
}

#[test]
fn long_yaml_with_a_comment_on_every_line_formats_in_linear_time() {
    let lines = repeated(200_000, |at| format!("k{at}: 1 # x\n"));
    assert_formats_in_time("comments.yaml", &lines);
}

#[cfg(feature = "markup")]
#[test]
fn a_long_svelte_else_if_chain_formats_in_linear_time() {
    let chain = "{:else if a === 1}\n y\n".repeat(40_000);
    assert_formats_in_time("chain.svelte", &format!("{{#if a}}\n x\n{chain}{{/if}}\n"));
}

#[cfg(feature = "markup")]
#[test]
fn long_svelte_markup_formats_in_linear_time() {
    assert_formats_in_time("siblings.svelte", &"<p>a</p>\n".repeat(80_000));
    assert_formats_in_time("inline.svelte", &"<b>a</b> <i>{b}</i> ".repeat(40_000));
    assert_formats_in_time("breaks.svelte", &"a<br />".repeat(40_000));
    assert_formats_in_time(
        "blocks.svelte",
        &"{#each a as b (b)}{b}{/each}\n".repeat(20_000),
    );
    let constants = "{@const b = 1}\n".repeat(40_000);
    assert_formats_in_time(
        "constants.svelte",
        &format!("{{#if a}}\n{constants}{{/if}}\n"),
    );
    let ignored = "<!-- prettier-ignore -->\n<p>a</p>\n".repeat(40_000);
    assert_formats_in_time("ignored.svelte", &ignored);
}

#[cfg(feature = "markup")]
#[test]
fn long_svelte_tags_and_code_format_in_linear_time() {
    let attributes = repeated(40_000, |at| format!(" a{at}={{b{at}}}"));
    assert_formats_in_time("attributes.svelte", &format!("<div{attributes}></div>\n"));
    let classes = "{a} b ".repeat(40_000);
    assert_formats_in_time(
        "classes.svelte",
        &format!("<div class=\"{classes}\"></div>\n"),
    );
    assert_formats_in_time(
        "objects.svelte",
        &"<div class=\"{a}\"></div>\n".repeat(40_000),
    );
    let comments = "// c\n a={1}\n".repeat(20_000);
    assert_formats_in_time("comments.svelte", &format!("<div\n{comments}></div>\n"));
    let script = "let a = 1;\n".repeat(40_000);
    assert_formats_in_time("script.svelte", &format!("<script>\n{script}</script>\n"));
    let styles = ".a { b: c; }\n".repeat(40_000);
    assert_formats_in_time("styles.svelte", &format!("<style>\n{styles}</style>\n"));
    let preformatted = "a {b}\n".repeat(80_000);
    assert_formats_in_time("pre.svelte", &format!("<pre>{preformatted}</pre>\n"));
}

#[test]
fn many_unclosed_markdown_directives_format_in_linear_time() {
    let quoted = repeated(16_000, |_| "> :::{code} py\n> a\n\nt\n\n".to_owned());
    assert_formats_in_time("quotes.md", &quoted);
    let listed = repeated(8_000, |_| "- :::{code} py\n  a\n".to_owned());
    assert_formats_in_time("lists.md", &listed);
}

#[test]
fn many_markdown_tags_on_one_line_format_in_linear_time() {
    let count = 16_000;
    let opened = "{{< a >}} ".repeat(count);
    let closed = "{{< /a >}} ".repeat(count);
    assert_formats_in_time("tags.md", &format!("{opened}\n{closed}\n"));
    assert_formats_in_time("items.md", &format!("- {opened}\n- {closed}\n"));
}

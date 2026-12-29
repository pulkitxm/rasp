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
fn a_long_value_of_loose_numbers_formats_in_linear_time() {
    let numbers = repeated(100_000, |at| format!(" {at}.5"));
    assert_formats_in_time("numbers.css", &format!("a{{b:^{numbers}}}\n"));
    assert_formats_in_time("call.css", &format!("a{{b:f(^{numbers})}}\n"));
    assert_formats_in_time("address.css", &format!("a{{b:()url(^{numbers})}}\n"));
}

#[test]
fn long_style_statements_with_odd_names_format_in_linear_time() {
    let addresses = " url()".repeat(100_000);
    assert_formats_in_time("addresses.less", &format!("a{{b:'+-';e:{addresses}}}\n"));
    let selectors = repeated(100_000, |at| format!(">>> .a{at},\n"));
    assert_formats_in_time("selectors.css", &format!("{selectors}b{{c:d}}\n"));
    assert_formats_in_time("nested.scss", &format!("a{{{selectors}b{{c:d}}}}\n"));
}

#[test]
fn many_percent_signs_and_comments_in_styles_format_in_linear_time() {
    let lines = "// 50 %foo\n".repeat(120_000);
    assert_formats_in_time("lines.scss", &format!("{lines}a{{b:c}}\n"));
    let ends = "// x */ %a\n".repeat(120_000);
    assert_formats_in_time("ends.scss", &format!("{ends}a{{b:c}}\n"));
    let rules = repeated(40_000, |at| format!("b:{{c:d}}\n%e{at}{{f:g}}\n"));
    assert_formats_in_time("rules.scss", &format!("a{{{rules}}}\n"));
    let ended = "url(a.-1.png);".repeat(60_000);
    assert_formats_in_time("ended.less", &format!(".m({ended}2);\n"));
    let addresses = "url(a.-1.png),".repeat(60_000);
    assert_formats_in_time("addresses.less", &format!(".m({addresses}2);\n"));
    let comments = "/* a */ ".repeat(20_000);
    assert_formats_in_time("import.css", &format!("@import {comments} \"b.css\";\n"));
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

#[test]
fn yaml_with_many_byte_order_marks_formats_in_linear_time() {
    let marks = "a\u{feff}".repeat(1_000_000);
    assert_formats_in_time("line.yaml", &format!("{marks}\n"));
    let notes = "# a\u{feff}\n".repeat(400_000);
    assert_formats_in_time("notes.yaml", &notes);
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

#[cfg(feature = "markup")]
#[test]
fn long_handlebars_templates_format_in_linear_time() {
    assert_formats_in_time("siblings.hbs", &"<p>a</p>\n".repeat(80_000));
    assert_formats_in_time("inline.hbs", &"<b>a</b> <i>{{b}}</i> ".repeat(40_000));
    assert_formats_in_time("blocks.hbs", &"{{#if a}}{{b}}{{/if}}\n".repeat(20_000));
    let ignored = "{{! prettier-ignore }}\n<p   >a</p>\n".repeat(20_000);
    assert_formats_in_time("ignored.hbs", &ignored);
    let attributes = repeated(40_000, |at| format!(" a{at}={{{{b}}}}"));
    assert_formats_in_time("attributes.hbs", &format!("<div{attributes}></div>\n"));
    let classes = "{{a}} b ".repeat(40_000);
    assert_formats_in_time("classes.hbs", &format!("<div class=\"{classes}\"></div>\n"));
    let script = "let a = 1;\n".repeat(40_000);
    assert_formats_in_time("script.hbs", &format!("<script>\n{script}</script>\n"));
    let mixed = "a({{b}});\n".repeat(20_000);
    assert_formats_in_time("mixed.hbs", &format!("<style>\n{mixed}</style>\n"));
    let preformatted = "a {{b}}\n".repeat(80_000);
    assert_formats_in_time("pre.hbs", &format!("<pre>{preformatted}</pre>\n"));
    for text in ["{{a ", "<!-- a ", "<a ", "{{! a "] {
        let text = text.repeat(80_000);
        let (_dir, root) = project(&[("open.hbs", &text)]);
        let (is_formatted, said) = finish_in_time(&root, "open.hbs", &["fmt", "."]);
        assert!(!is_formatted, "{said}");
        let after = std::fs::read_to_string(root.join("open.hbs")).unwrap();
        assert!(after == text, "a template that does not parse was written");
    }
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

#[test]
fn many_markdown_tags_above_one_end_format_in_linear_time() {
    let tags = "{% a %}\nx: y\n\n".repeat(40_000);
    assert_formats_in_time("data.md", &format!("{tags}{{% enda %}}\n\nb\n"));
}

#[test]
fn long_markdown_lists_beside_template_tags_format_in_linear_time() {
    assert_formats_in_time("tags.md", &"- a\n{% x %}\n".repeat(100_000));
    assert_formats_in_time("apart.md", &"- a\n\n{% x %}\n\n".repeat(50_000));
    assert_formats_in_time("empty.md", &"{% x %}\n- \n".repeat(50_000));
    assert_formats_in_time("columns.md", &"- a\n\n - b\n\n{% x %}\n\n".repeat(30_000));
}

#[test]
fn a_long_run_of_markdown_emphasis_marks_is_too_deep_to_format() {
    for mark in ["*", "_"] {
        let marks = mark.repeat(50_000);
        let text = format!("{marks}a{marks}\n");
        let (_dir, root) = project(&[("marks.md", &text)]);
        let (formatted, message) = finish_in_time(&root, "marks.md", &["fmt", "."]);
        assert!(!formatted, "{message}");
        assert!(message.contains("too deep to format"), "{message}");
        assert_eq!(
            std::fs::read_to_string(root.join("marks.md")).unwrap(),
            text
        );
    }
}

#[test]
fn many_markdown_links_and_emphases_on_one_line_format_in_linear_time() {
    assert_formats_in_time("links.md", &"[a](b\\)c) *d* ".repeat(60_000));
    assert_formats_in_time("titles.md", &"[a](b 'c') ".repeat(60_000));
    assert_formats_in_time("codes.md", &"``a`` ".repeat(100_000));
    assert_formats_in_time("nested.md", &"![a [b](c) *d*](e) ".repeat(40_000));
}

#[cfg(feature = "markup")]
#[test]
fn long_astro_texts_with_written_spaces_format_in_linear_time() {
    let words = "y{\" \"}".repeat(80_000);
    assert_formats_in_time("last.astro", &format!("<b>x</b>\n{words}"));
    let spaces = "{\" \"}".repeat(80_000);
    assert_formats_in_time("spaces.astro", &format!("<div>a <b>x</b>{spaces}</div>\n"));
    let brackets = "a <{\" \"}\n".repeat(80_000);
    assert_formats_in_time("brackets.astro", &format!("<p>{brackets}</p>\n"));
}

#[cfg(feature = "markup")]
#[test]
fn many_brackets_in_astro_code_are_read_once() {
    let braces = "<{a".repeat(80_000);
    assert_formats_in_time("string.astro", &format!("<p>{{\"{braces}\"}}</p>\n"));
    let comments = "< /*".repeat(80_000);
    assert_formats_in_time("comments.astro", &format!("{{<b>x</b>}}{{`{comments}`}}\n"));
    assert_formats_in_time("text.astro", &format!("{{<p>x</p><p>a {comments}</p>}}\n"));
}

#[cfg(feature = "markup")]
#[test]
fn many_iframes_format_in_linear_time() {
    let closed = "<iframe src=\"a\"></iframe>\n".repeat(40_000);
    assert_formats_in_time("closed.html", &closed);
    let empty = "<iframe src=\"a\" />\n".repeat(40_000);
    assert_formats_in_time("empty.vue", &format!("<template>\n{empty}</template>\n"));
}

#[test]
fn markdown_with_many_open_template_tags_formats_in_linear_time() {
    assert_formats_in_time("open.md", &"{{< a\n".repeat(100_000));
    let far = "{% a\n{{% b\n".repeat(50_000);
    assert_formats_in_time("far.md", &format!("{far}%}}\n"));
}

#[test]
fn markdown_with_many_numbered_tags_or_definitions_formats_in_linear_time() {
    assert_formats_in_time("tags.md", &"<1>\n\n```\nb\n```\n".repeat(50_000));
    assert_formats_in_time("fences.md", &"<1>\n~~~\n~~~\n".repeat(50_000));
    let definitions = repeated(100_000, |at| format!("[r{at}]: x\n"));
    assert_formats_in_time("a.md", &format!("{{{{x}}}}\n{definitions}text\n"));
}

#[cfg(feature = "markup")]
#[test]
fn deep_fragments_and_long_words_of_an_older_astro_format_in_linear_time() {
    let deep = format!("{}y{}\n", "{a && <>x ".repeat(60), "</>}".repeat(60));
    let wide = format!("<>{}</>\n", "\"\"".repeat(60_000));
    for page in [deep, wide] {
        let manifest = "{ \"dependencies\": { \"astro\": \"5.0.0\" } }\n";
        let (_dir, root) = project(&[("package.json", manifest), ("a.astro", &page)]);
        let (formatted, message) = finish_in_time(&root, "a.astro", &["fmt", "."]);
        assert!(formatted, "{message}");
        let after = std::fs::read_to_string(root.join("a.astro")).unwrap();
        let marks = |text: &str| text.matches(['x', 'y', '"']).count();
        assert_eq!(marks(&after), marks(&page));
    }
}

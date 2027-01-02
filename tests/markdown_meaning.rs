#[path = "../crates/rasp-markdown/tests/shape/mod.rs"]
mod shape;

use markdown::{Constructs, Options, to_html_with_options};

fn shown(text: &str, mut options: Options) -> String {
    options.compile.allow_dangerous_html = true;
    shape::of(&to_html_with_options(text, &options).unwrap())
}

fn rendered(text: &str) -> String {
    shown(text, Options::gfm())
}

fn rendered_as_mdx(text: &str) -> String {
    let mut options = Options::gfm();
    options.parse.constructs = Constructs {
        gfm_autolink_literal: true,
        gfm_footnote_definition: true,
        gfm_label_start_footnote: true,
        gfm_strikethrough: true,
        gfm_table: true,
        gfm_task_list_item: true,
        ..Constructs::mdx()
    };
    shown(text, options)
}

const TEXTS: &[(&str, &str)] = &[
    (
        "a | b\n--- | ---\n#x | y\n",
        "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>#x</td><td>y</td></tr></tbody></table>",
    ),
    (
        "a | b\n--- | ---\n`x` | y\n",
        "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td><code>x</code></td><td>y</td></tr></tbody></table>",
    ),
    (
        "a | b\n--- | ---\n*x* | y\n",
        "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td><em>x</em></td><td>y</td></tr></tbody></table>",
    ),
    (
        "a | b\n--- | ---\n**x** | y\n",
        "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td><strong>x</strong></td><td>y</td></tr></tbody></table>",
    ),
    (
        "#x | y\n--- | ---\nc | d\n",
        "<table><thead><tr><th>#x</th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
    ),
    (
        "`x` | y\n--- | ---\nc | d\n",
        "<table><thead><tr><th><code>x</code></th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
    ),
    (
        "*x* | y\n--- | ---\nc | d\n",
        "<table><thead><tr><th><em>x</em></th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
    ),
    (
        "**x** | y\n--- | ---\nc | d\n",
        "<table><thead><tr><th><strong>x</strong></th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
    ),
    ("- a\n\nb\n10) c", "<ul><li>a</li></ul><p>b 10) c</p>"),
    ("- a\n\nb\n    c", "<ul><li>a</li></ul><p>b c</p>"),
    ("- a\n\n*b*\n\tc", "<ul><li>a</li></ul><p><em>b</em>c</p>"),
    ("- a\n\n#b\n\tc", "<ul><li>a</li></ul><p>#b c</p>"),
    (
        "- a\n\n# b\n    c",
        "<ul><li>a</li></ul><h1>b</h1><pre><code>c</code></pre>",
    ),
    (
        "- a\n\n***\n    c",
        "<ul><li>a</li></ul><hr><pre><code>c</code></pre>",
    ),
    (
        "- a\n\n~~~\n~~~\n    c",
        "<ul><li>a</li></ul><pre><code></code></pre><pre><code>c</code></pre>",
    ),
    (
        "- a\n\nb\n===\n    c",
        "<ul><li>a</li></ul><h1>b</h1><pre><code>c</code></pre>",
    ),
    (
        "- a\n\n- - -\n10) c",
        "<ul><li>a</li></ul><hr><ol start=\"10\"><li>c</li></ol>",
    ),
    ("- a\n\n[b]: c\n10) d", "<ul><li>a</li></ul><p>10) d</p>"),
    ("-\nb\n    c", "<ul><li></li></ul><p>b c</p>"),
    ("-\nb\n10) c", "<ul><li></li></ul><p>b 10) c</p>"),
    (
        ":|\n* #\n||\n|-",
        "<p>:|</p><ul><li><h1></h1></li></ul><table><thead><tr><th></th></tr></thead></table>",
    ),
    (
        "a\n>     b",
        "<p>a</p><blockquote><pre><code>b</code></pre></blockquote>",
    ),
    (
        "a\n-     b",
        "<p>a</p><ul><li><pre><code>b</code></pre></li></ul>",
    ),
    (
        "a | b\n- | -\n>     c",
        "<p>a | b</p><ul><li>| -</li></ul><blockquote><pre><code>c</code></pre></blockquote>",
    ),
    (
        "a\n1.     b",
        "<p>a</p><ol><li><pre><code>b</code></pre></li></ol>",
    ),
    (
        "- a\n-     b",
        "<ul><li>a</li><li><pre><code>b</code></pre></li></ul>",
    ),
    (
        "a\n> b\n>     c",
        "<p>a</p><blockquote><p>b c</p></blockquote>",
    ),
    (
        "- a\nb\n>     c",
        "<ul><li>a b</li></ul><blockquote><pre><code>c</code></pre></blockquote>",
    ),
    (
        "1. ```\n   a\n1. b\n1. c",
        "<ol><li><pre><code>a</code></pre></li><li>b</li><li>c</li></ol>",
    ),
    (
        "1. ```\n   a\n\n1. b\n1. c",
        "<ol><li><pre><code>a</code></pre></li><li>b</li><li>c</li></ol>",
    ),
    (
        "* ```\n1. a\n",
        "<ul><li><pre><code></code></pre></li></ul><ol><li>a</li></ol>",
    ),
    (
        "- ```\n  a\n\n\n- b",
        "<ul><li><pre><code>a</code></pre></li><li>b</li></ul>",
    ),
    ("- <!--\n  a\n- b", "<ul><li><!--\na\n</li><li>b</li></ul>"),
    (
        "- ```\n  a\n\nb",
        "<ul><li><pre><code>a</code></pre></li></ul><p>b</p>",
    ),
    (
        "[http://a.b/**x**/c](/d)",
        "<p><a href=\"/d\">http://a.b/<strong>x</strong>/c</a></p>",
    ),
    (
        "[www.a.b/**x**/c](/d)",
        "<p><a href=\"/d\">www.a.b/<strong>x</strong>/c</a></p>",
    ),
    (
        "![http://a.b/**x**/c](/d)",
        "<p><img src=\"/d\" alt=\"http://a.b/x/c\"></p>",
    ),
    (
        "[http://a.b/**x**/c",
        "<p>[http://a.b/<strong>x</strong>/c</p>",
    ),
    (
        "[a] http://a.b/**x**/c",
        "<p>[a] <a href=\"http://a.b/**x**/c\">http://a.b/**x**/c</a></p>",
    ),
    ("- <?\n- b", "<ul><li><?\n</li><li>b</li></ul>"),
    ("1. <?\n- ", "<ol><li><?\n</li></ol><ul><li></li></ul>"),
    (
        "- | a |\n  | --- |\n- <",
        "<ul><li><table><thead><tr><th>a</th></tr></thead></table></li><li>&lt;</li></ul>",
    ),
    (
        "Prices\n    a | b\n--- | ---\nc | d\n",
        "<p>Prices</p><table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
    ),
    (
        "Prices\n\ta | b\n--- | ---\n",
        "<p>Prices</p><table><thead><tr><th>a</th><th>b</th></tr></thead></table>",
    ),
    (
        "Prices\n    <b>a</b> | b\n--- | ---\n",
        "<p>Prices</p><table><thead><tr><th><b>a</b></th><th>b</th></tr></thead></table>",
    ),
    (
        "Prices\na | b\n    --- | ---\n",
        "<p>Prices a | b --- | ---</p>",
    ),
    (
        "Prices\n    a | b\n--- | --- | ---\n",
        "<p>Prices a | b --- | --- | ---</p>",
    ),
    (
        "Prices\n\n    a | b\n--- | ---\n",
        "<p>Prices</p><pre><code>a | b</code></pre><p>--- | ---</p>",
    ),
];

fn is_formatted(name: &str, text: &str, html: &str, read: fn(&str) -> String) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    let mut before = None;
    for _ in 0..2 {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", name])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let told = String::from_utf8(output.stderr).unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        if told.contains("is not safe to format") {
            assert_eq!(written, text);
            return false;
        }
        assert!(output.status.success(), "{name} {text:?}: {told}");
        assert_eq!(read(&written), shape::of(html), "{text:?} {written:?}");
        assert!(
            before.is_none_or(|before| before == written),
            "{text:?} {written:?}"
        );
        before = Some(written);
    }
    true
}

#[test]
fn rasp_fmt_keeps_what_github_shows() {
    for (text, html) in TEXTS {
        assert!(is_formatted("a.md", text, html, rendered), "{text:?}");
    }
}

const SPREAD_IN_MDX: (&str, &str) = (
    "1. ```\n   a\n\n1. b\n1. c",
    "<ol><li><pre><code>a</code></pre></li><li><p>b</p></li><li><p>c</p></li></ol>",
);

#[test]
fn rasp_fmt_keeps_what_github_shows_in_mdx_or_leaves_the_file_alone() {
    let is_the_same_in_mdx = |text: &str| !text.contains(['<', '{']) && !text.contains("    ");
    let texts = TEXTS
        .iter()
        .filter(|(text, _)| is_the_same_in_mdx(text) && *text != SPREAD_IN_MDX.0)
        .chain([&SPREAD_IN_MDX]);
    let left: Vec<&str> = texts
        .filter(|(text, html)| !is_formatted("a.mdx", text, html, rendered_as_mdx))
        .map(|(text, _)| *text)
        .collect();
    assert_eq!(
        left,
        [
            "- a\n\n[b]: c\n10) d",
            "-\nb\n10) c",
            ":|\n* #\n||\n|-",
            "- ```\n  a\n\n\n- b",
        ]
    );
}

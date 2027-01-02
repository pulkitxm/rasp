mod shape;

use markdown::{CompileOptions, Options, to_html_with_options};

fn rendered(text: &str) -> String {
    let options = Options {
        compile: CompileOptions {
            allow_dangerous_html: true,
            ..CompileOptions::gfm()
        },
        ..Options::gfm()
    };
    shape::of(&to_html_with_options(text, &options).unwrap())
}

#[test]
fn a_container_ends_a_table_when_its_line_stays_open_at_the_end_as_on_github() {
    let table = "<table><thead><tr><th>a</th></tr></thead></table>";
    for (line, html) in [
        ("- <b", "<ul><li>&lt;b</li></ul>"),
        ("> <b", "<blockquote><p>&lt;b</p></blockquote>"),
        ("- **", "<ul><li>**</li></ul>"),
        ("> `b", "<blockquote><p>`b</p></blockquote>"),
        ("1. ~", "<ol><li>~</li></ol>"),
    ] {
        let text = format!("| a |\n|-|\n{line}");
        assert_eq!(
            rendered(&text),
            shape::of(&format!("{table}{html}")),
            "{text:?}"
        );
        markdown::to_mdast(&text, &markdown::ParseOptions::gfm()).unwrap();
    }
    let list = "- | a |\n  | --- |\n- <";
    assert_eq!(
        rendered(list),
        shape::of(&format!("<ul><li>{table}</li><li>&lt;</li></ul>"))
    );
    markdown::to_mdast(list, &markdown::ParseOptions::gfm()).unwrap();
}

#[test]
fn a_table_line_can_start_with_any_character_as_on_github() {
    for (text, html) in [
        (
            "a | b\n--- | ---\n#x | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>#x</td><td>y</td></tr></tbody></table>",
        ),
        (
            "a | b\n--- | ---\n$x$ | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>$x$</td><td>y</td></tr></tbody></table>",
        ),
        (
            "a | b\n--- | ---\n`x` | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td><code>x</code></td><td>y</td></tr></tbody></table>",
        ),
        (
            "a | b\n--- | ---\n~x~ | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td><del>x</del></td><td>y</td></tr></tbody></table>",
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
            "a | b\n--- | ---\n_x_ | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td><em>x</em></td><td>y</td></tr></tbody></table>",
        ),
        (
            "a | b\n--- | ---\n{x} | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>{x}</td><td>y</td></tr></tbody></table>",
        ),
        (
            "a | b\n--- | ---\nex | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>ex</td><td>y</td></tr></tbody></table>",
        ),
        (
            "a | b\n--- | ---\nix | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>ix</td><td>y</td></tr></tbody></table>",
        ),
        (
            "a | b\n--- | ---\n$$\nx | y\n$$\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>$$</td><td></td></tr><tr><td>x</td><td>y</td></tr><tr><td>$$</td><td></td></tr></tbody></table>",
        ),
        (
            "#x | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th>#x</th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
        (
            "$x$ | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th>$x$</th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
        (
            "`x` | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th><code>x</code></th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
        (
            "~x~ | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th><del>x</del></th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
        (
            "*x* | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th><em>x</em></th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
        (
            "**x** | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th><strong>x</strong></th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
        (
            "_x_ | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th><em>x</em></th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
        (
            "{x} | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th>{x}</th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
        (
            "ex | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th>ex</th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
        (
            "ix | y\n--- | ---\nc | d\n",
            "<table><thead><tr><th>ix</th><th>y</th></tr></thead><tbody><tr><td>c</td><td>d</td></tr></tbody></table>",
        ),
    ] {
        assert_eq!(rendered(text), shape::of(html), "{text:?}");
    }
}

#[test]
fn another_block_below_a_table_ends_it_as_on_github() {
    for (text, html) in [
        (
            "a | b\n--- | ---\n# x | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><h1>x | y</h1>",
        ),
        (
            "a | b\n--- | ---\n```\nx | y\n```\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><pre><code>x | y</code></pre>",
        ),
        (
            "a | b\n--- | ---\n~~~\nx | y\n~~~\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><pre><code>x | y</code></pre>",
        ),
        (
            "a | b\n--- | ---\n* x | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><ul><li>x | y</li></ul>",
        ),
        (
            "a | b\n--- | ---\n- x | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><ul><li>x | y</li></ul>",
        ),
        (
            "a | b\n--- | ---\n1. x | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><ol><li>x | y</li></ol>",
        ),
        (
            "a | b\n--- | ---\n> x | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><blockquote><p>x | y</p></blockquote>",
        ),
        (
            "a | b\n--- | ---\n***\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><hr>",
        ),
        (
            "a | b\n--- | ---\n___\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><hr>",
        ),
        (
            "a | b\n--- | ---\n<div>x | y</div>\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><div>x | y</div>",
        ),
        (
            "a | b\n--- | ---\n    x | y\n",
            "<table><thead><tr><th>a</th><th>b</th></tr></thead></table><pre><code>x | y</code></pre>",
        ),
    ] {
        assert_eq!(rendered(text), shape::of(html), "{text:?}");
    }
}

#[test]
fn a_paragraph_below_a_closed_container_goes_on_as_on_github() {
    for (text, html) in [
        ("- a\n\nb\n10) c", "<ul><li>a</li></ul><p>b 10) c</p>"),
        ("- a\n\nb\n    c", "<ul><li>a</li></ul><p>b c</p>"),
        ("- a\n\n*b*\n\tc", "<ul><li>a</li></ul><p><em>b</em>c</p>"),
        ("- a\n\n#b\n\tc", "<ul><li>a</li></ul><p>#b c</p>"),
        (
            "- a\n\n_b\n[c]: d\n\n[c]",
            "<ul><li>a</li></ul><p>_b [c]: d</p><p>[c]</p>",
        ),
        ("1. a\n\nb\n2. c", "<ol><li>a</li></ol><p>b 2. c</p>"),
        (
            "- a\n\nb\n1. c",
            "<ul><li>a</li></ul><p>b</p><ol><li>c</li></ol>",
        ),
        (
            "- a\n\nb\n- c",
            "<ul><li>a</li></ul><p>b</p><ul><li>c</li></ul>",
        ),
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
        ("- a\n\nb\n*\n\nc", "<ul><li>a</li></ul><p>b *</p><p>c</p>"),
        ("-\nb\n    c", "<ul><li></li></ul><p>b c</p>"),
        ("-\nb\n10) c", "<ul><li></li></ul><p>b 10) c</p>"),
    ] {
        assert_eq!(rendered(text), shape::of(html), "{text:?}");
    }
}

#[test]
fn the_cells_of_a_table_below_a_closed_container_are_counted_as_on_github() {
    for (text, html) in [
        (
            ":|\n* #\n||\n|-",
            "<p>:|</p><ul><li><h1></h1></li></ul><table><thead><tr><th></th></tr></thead></table>",
        ),
        (
            "a |\n* # b\n| c |\n| - |",
            "<p>a |</p><ul><li><h1>b</h1></li></ul><table><thead><tr><th>c</th></tr></thead></table>",
        ),
    ] {
        assert_eq!(rendered(text), shape::of(html), "{text:?}");
    }
}

#[test]
fn code_starts_a_container_below_a_paragraph_as_on_github() {
    for (text, html) in [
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
            "> b\n<i>\n#B</i>\n\nc",
            "<blockquote><p>b</p></blockquote><i>#B</i><p>c</p>",
        ),
    ] {
        assert_eq!(rendered(text), shape::of(html), "{text:?}");
    }
}

#[test]
fn an_item_below_an_unclosed_block_stays_in_its_list_as_on_github() {
    for (text, html) in [
        (
            "1. ```\n   a\n1. b\n1. c",
            "<ol><li><pre><code>a</code></pre></li><li>b</li><li>c</li></ol>",
        ),
        (
            "1. ```\n   a\n\n1. b\n1. c",
            "<ol><li><pre><code>a</code></pre></li><li>b</li><li>c</li></ol>",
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
        ("- <?\n- b", "<ul><li><?\n</li><li>b</li></ul>"),
        ("1. <?\n- ", "<ol><li><?\n</li></ol><ul><li></li></ul>"),
        (
            "- ```\n1. a",
            "<ul><li><pre><code></code></pre></li></ul><ol><li>a</li></ol>",
        ),
    ] {
        assert_eq!(rendered(text), shape::of(html), "{text:?}");
        markdown::to_mdast(text, &markdown::ParseOptions::gfm()).unwrap();
    }
}

#[test]
fn an_address_in_open_brackets_is_text_as_on_github() {
    for (text, html) in [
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
    ] {
        assert_eq!(rendered(text), shape::of(html), "{text:?}");
    }
}

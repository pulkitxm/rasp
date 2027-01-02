use std::path::Path;
use std::process::Command;

fn found(root: &Path) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["check", "--format", "compact"])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    let lines = printed.lines().filter(|line| line.contains("no-comments"));
    lines
        .map(|line| {
            let mut parts = line.split(':');
            let (file, row) = (parts.next().unwrap(), parts.next().unwrap());
            format!("{file}:{row}")
        })
        .collect()
}

#[test]
fn comments_are_found_outside_of_texts_only() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join("rasp.toml"), "[rules]\nno-comments = \"warn\"\n").unwrap();
    for (name, text) in [
        (
            "a.kt",
            "val a = \"\"\"\n  \"src/**\" \"b/**/c\"\n\"\"\"\n// first note\nval b = 1 /* c /* d */ e */\n",
        ),
        (
            "b.swift",
            "let a = \"\"\"\n  \"/*\"\n  \"\"\"\nfunc b() {}\n// second note\n",
        ),
        (
            "c.php",
            "<p>don't # a</p>\n<?php\n$a = '# b';\n$c = <<<D\n// e\nD;\n#[F]\nfunction f() {} # third note\n",
        ),
    ] {
        std::fs::write(root.join(name), text).unwrap();
    }
    let mut lines = found(root);
    lines.sort_unstable();
    assert_eq!(lines, ["a.kt:4", "a.kt:5", "b.swift:5", "c.php:8"]);
}

fn found_in(options: &str, name: &str, text: &str) -> Vec<String> {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(
        root.join("rasp.toml"),
        format!("preset = \"none\"\n\n[rules]\nno-comments = {{ level = \"warn\"{options} }}\n"),
    )
    .unwrap();
    std::fs::write(root.join(name), text).unwrap();
    let mut lines = found(root);
    lines.sort_by_key(|line| line.rsplit(':').next().unwrap().parse::<usize>().unwrap());
    lines
        .iter()
        .map(|line| line.rsplit(':').next().unwrap().to_owned())
        .collect()
}

const NONE: [&str; 0] = [];

#[test]
fn a_page_shows_the_comments_of_its_scripts_and_styles() {
    let page = "<!-- a -->\n<script>\nconst a = \"/* no */\"; /* b */\n</script>\n<style>\na { background: url(//b); } /* c */\n</style>\n<!--\n<script>\n// inside of a comment\n</script>\n-->\n<STYLE media=\"a > b\">\n/* d */\n</STYLE>\n";
    assert_eq!(found_in("", "a.html", page), ["1", "3", "6", "8", "14"]);
    let one = "<!-- a --><script>/* b */</script><style>/* c */</style>\n";
    assert_eq!(found_in("", "a.html", one), ["1", "1", "1"]);
    let data = "<script type=\"application/ld+json\">\n{ \"a\": \"b\" } // c\n</script>\n<script type=\"text/template\">\n<!-- d -->\n// e\n</script>\n<styled-a>\n/* f */\n</styled-a>\n";
    assert_eq!(found_in("", "a.html", data), ["5"]);
    let hidden = "<script><!--\nconst a = 1;\n//--></script>\n<style>/* b */</style>\n";
    assert_eq!(found_in("", "a.html", hidden), ["1", "4"]);
}

#[test]
fn a_page_is_read_as_its_tags_and_ticks_say() {
    let page = "<script type=\"module\" src=\"json.js\">\n// a\n</script>\n<script data-app=\"x-json\" type=module>\n// b\n</script>\n<script type=\"importmap\">\n{ \"c\": \"d\" } // e\n</script>\n";
    assert_eq!(found_in("", "a.html", page), ["2", "5"]);
    let astro = "\u{feff}---\n// a\n---\n<p>b</p>\n";
    assert_eq!(found_in("", "a.astro", astro), ["2"]);
    let guide = "`` <!-- a --> ``\n\n`b` <!-- c --> `d`\n\n``` <!-- ` --> ```\n\n`` e <!-- f -->\n";
    assert_eq!(found_in("", "a.md", guide), ["3", "7"]);
}

#[test]
fn a_component_shows_the_comments_of_its_styles() {
    let text = "<script lang=\"ts\">\n// a\n</script>\n<p>b</p>\n<style lang=\"scss\">\n// c\np { color: red; }\n</style>\n";
    for name in ["a.vue", "a.svelte"] {
        assert_eq!(found_in("", name, text), ["2", "6"], "{name}");
    }
    let astro = "---\n// a\nconst b = 1;\n---\n<p>c</p>\n<script src=\"d\" />\n<p>/* e */</p>\n<style>\n/* f */\n</style>\n";
    assert_eq!(found_in("", "a.astro", astro), ["2", "9"]);
}

#[test]
fn a_style_in_xml_is_no_style_sheet() {
    let text = "<?xml version=\"1.0\"?>\n<resources>\n<style name=\"App\">\n<item name=\"a\">b</item>\n<!-- c -->\n<item name=\"d\">https://example.com/e</item>\n</style>\n<script>http://example.com/f</script>\n</resources>\n";
    for name in ["styles.xml", "a.xsl"] {
        assert_eq!(found_in("", name, text), ["5"], "{name}");
    }
}

#[test]
fn a_drawing_shows_its_comments() {
    let one = "<svg><!-- note --></svg>\n";
    assert_eq!(found_in("", "a.svg", one), ["1"]);
    let text = "<svg xmlns=\"http://www.w3.org/2000/svg\">\n<style/>\n<!-- a -->\n<style>\n/* b */\n.c { fill: red; }\n</style>\n<text>/* d */</text>\n</svg>\n";
    assert_eq!(found_in("", "a.svg", text), ["3", "5"]);
}

#[test]
fn character_data_holds_no_comment() {
    let text = "<svg>\n<!-- a -->\n<text><![CDATA[\n<!-- b -->\n]]></text>\n<!-- c -->\n</svg>\n";
    for name in ["a.svg", "a.xml"] {
        assert_eq!(found_in("", name, text), ["2", "6"], "{name}");
    }
}

#[test]
fn lua_shows_its_comments() {
    let text = "--!strict\nlocal x = 1 -- a\nlocal y = \"-- b\" .. '-- c'\n--[[ d\n-- e\n]]\nlocal z = [[\n-- f\n]]\n--[==[ g ]] h ]==]\nlocal w = [=[ -- i ]] -- j ]=]\n-- luacheck: ignore\nreturn x -- k\n";
    for name in ["a.lua", "a.luau"] {
        assert_eq!(found_in("", name, text), ["2", "4", "10", "13"], "{name}");
    }
}

#[test]
fn a_mark_in_a_literal_starts_no_comment() {
    let lua = "local a = [====[ -- b ]====]\n--[====[ c\n'd\n]====]\nlocal e = '--f' -- g\n";
    assert_eq!(found_in("", "a.lua", lua), ["2", "5"]);
    assert_eq!(found_in("", "a.nim", "# a\nlet b = '#'\n"), ["1"]);
}

#[test]
fn other_languages_show_their_comments() {
    for (name, text, expected) in [
        (
            "a.dart",
            "// a\nvar b = '// c'; // d\n// ignore: e\n",
            ["1", "2"],
        ),
        ("a.scala", "/* a */\nval b = \"// c\" // d\n", ["1", "2"]),
        ("a.jl", "# a\nb = \"# c\" # d\n", ["1", "2"]),
        ("a.zig", "// a\nconst b = \"// c\"; // d\n", ["1", "2"]),
        ("a.proto", "// a\nstring b = 1; // c\n", ["1", "2"]),
        ("a.gemspec", "# a\nb = '# c' # d\n", ["1", "2"]),
    ] {
        assert_eq!(found_in("", name, text), expected, "{name}");
    }
    for name in [".gitignore", "a.ini", "a.txt", "LICENSE"] {
        assert_eq!(found_in("", name, "# a\nb\n"), NONE, "{name}");
    }
}

const GUIDE: &str = "# Title\n\n<!-- a -->\n\n```js\nconst a = 1; // b\n```\n\nText with `<!-- c -->` and it's fine.\n\n- item\n\n  ~~~html\n  <!-- d -->\n  <script>/* e */</script>\n  ~~~\n\n```text\n// f\n```\n\n````md\n```py\n# g\n```\n<!-- h -->\n````\n\n<!-- i -->\n";
const PAGE: &str = "<!-- a -->\n<pre><code class=\"language-js\">const b = &quot;// c&quot;; // d &lt; e\n<span class=\"f\">// g</span>\n</code></pre>\n<pre class=\"lang-py\">\n# h\n</pre>\n<code>// i</code>\n<code class=\"language-text\">// j</code>\n";

#[test]
fn code_examples_are_read_only_when_asked() {
    assert_eq!(found_in("", "a.md", GUIDE), ["3", "29"]);
    assert_eq!(found_in("", "a.html", PAGE), ["1"]);
    let examples = ", examples = true";
    assert_eq!(
        found_in(examples, "a.md", GUIDE),
        ["3", "6", "14", "15", "26", "29"]
    );
    assert_eq!(found_in(examples, "a.html", PAGE), ["1", "2", "3", "6"]);
}

#[test]
fn a_wrong_option_names_the_known_ones() {
    for (options, message) in [
        (
            ", example = true",
            "it takes `level`, `allow` and `examples`",
        ),
        (", examples = \"yes\"", "must be `true` or `false`"),
    ] {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(
            project.path().join("rasp.toml"),
            format!("[rules]\nno-comments = {{ level = \"warn\"{options} }}\n"),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("check")
            .current_dir(project.path())
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(2), "{said}");
        assert!(said.contains(message), "{said}");
    }
}

#[test]
fn the_directives_of_html_validate_stay_and_other_comments_do_not() {
    for directive in [
        "[html-validate-disable-next no-inline-style]",
        "[html-validate-disable-next void-style, no-inline-style -- the mail client needs it]",
        "[html-validate-disable no-inline-style]",
        "[html-validate-enable no-inline-style]",
        "[html-validate-disable-block no-inline-style: the mail client needs it]",
    ] {
        let page = format!("<!-- {directive} -->\n<p style=\"color: red\">a</p>\n<!-- b -->\n");
        assert_eq!(found_in("", "a.html", &page), ["3"], "{directive}");
    }
    for plain in [
        "html-validate-disable-next no-inline-style",
        "[html-validate] is used here",
        "[html-validate-disabled]",
        "see [html-validate-disable-next void-style] above",
        "[html-validate-disable-next void-style] and more",
    ] {
        let page = format!("<!-- {plain} -->\n<p>a</p>\n");
        assert_eq!(found_in("", "a.html", &page), ["1"], "{plain}");
    }
}

#[test]
fn a_style_in_a_data_file_is_no_style_sheet() {
    let styles = "<resources>\n  <!-- a -->\n  <style name=\"A\">\n    <!-- b -->\n    <item name=\"c\">/* d */</item>\n  </style>\n  <script>// e</script>\n</resources>\n";
    for name in ["styles.xml", "a.resx", "a.xaml", "a.csproj"] {
        assert_eq!(found_in("", name, styles), ["2", "4"], "{name}");
    }
    let drawing = "<svg>\n<style>\n/* a */\n</style>\n</svg>\n";
    assert_eq!(found_in("", "a.svg", drawing), ["3"]);
}

#[test]
fn comments_that_another_program_reads_stay() {
    for (name, text, rows) in [
        (
            "task.sh",
            "#!/usr/bin/env bash\n#MISE description=\"Build\"\n# [MISE] alias=\"b\"\n#USAGE flag \"--a\" help=\"b\"\n# MISE is a program\n# USAGE of this script\n# USAGE example of it\n# [USAGE] arg \"<a>\"\necho a\n",
            &["5", "6", "7"][..],
        ),
        (
            "a.html",
            "<!--#if (a) -->\n<p>a</p>\n<!--#elseif (b) -->\n<!--#else-->\n<!--#endif -->\n<!--#include virtual=\"a.html\" -->\n<!--# note -->\n<!-- #if a note -->\n",
            &["7", "8"],
        ),
        (
            "a.js",
            "//#if (a)\nconst a = 1;\n//#endif\n//#note\n",
            &["4"],
        ),
        (
            "a.css",
            "/*rtl:ignore*/\na { left: 0; }\n/* rtl:begin:ignore */\n/* rtl is a direction */\n",
            &["4"],
        ),
        (
            "a.dart",
            "// ignore:unused_element\nint a = 1;\n// ignore_for_file:b, c\n// ignore: d\n// ignore this\n//ignore: e\n",
            &["5"],
        ),
        (
            "a.ts",
            "// ignore:old\nexport const a = 1;\n// ignore: old\n",
            &["1", "3"],
        ),
        ("a.py", "# ignore: old\na = 1\n", &["1"]),
        ("a.go", "// ignore_for_file: old\npackage a\n", &["1"]),
        (
            "a.cpp",
            "//#include \"old.h\"\n//#endif\nint a;\n",
            &["1", "2"],
        ),
        (
            "a.c",
            "//#include \"old.h\"\n//#if DEBUG\nint a;\n",
            &["1", "2"],
        ),
        ("a.swift", "//#if DEBUG\nlet a = 1\n", &["1"]),
    ] {
        assert_eq!(found_in("", name, text), rows, "{name}");
    }
}

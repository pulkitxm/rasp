use std::path::Path;

use super::super::parse::{Module, parse};

fn read(name: &str, source: &str) -> Module {
    parse(Path::new(name), source, false)
}

fn imports(name: &str, source: &str) -> Vec<String> {
    let module = read(name, source);
    assert_eq!(module.broken, None, "{name}\n{source}");
    let mut found: Vec<String> = module
        .imports
        .into_iter()
        .map(|import| import.specifier)
        .collect();
    found.sort();
    found.dedup();
    found
}

#[test]
fn script_blocks_keep_offsets() {
    let source = "<template><A/></template>\n<script setup lang=\"ts\">\nimport A from './A.vue'\n</script>\n";
    let m = parse(Path::new("x.vue"), source, false);
    assert_eq!(
        m.imports.first().map(|i| i.specifier.as_str()),
        Some("./A.vue"),
        "vue import"
    );
    assert_eq!(
        m.imports.first().map(|i| m.line_col(i.pos).0),
        Some(3),
        "line kept"
    );
}

const SIDE: &str = "<script>import { t } from \"./side\"; t();</script>\n";

#[test]
fn every_script_of_a_correct_component_is_read() {
    for (name, before) in [
        (
            "a.vue",
            "<script lang=\"ts\">const first = <T>(x: T[]) => x[0];</script>\n",
        ),
        (
            "a.vue",
            "<script setup lang=\"ts\" generic=\"T extends { a: string[] }\">let a = 1</script>\n",
        ),
        (
            "a.vue",
            "<script src=\"./other.ts\" />\n<template><p v-if=\"a > 1\">it's</p></template>\n",
        ),
        (
            "a.svelte",
            "<script lang=\"ts\">const n = <number>JSON.parse(\"1\");</script>\n",
        ),
        ("a.svelte", "{@html `<script>${code}</script>`}\n"),
        (
            "a.vue",
            "<template><p title=\"a <script> tag\">it's</p></template>\n",
        ),
        ("a.vue", "<p v-text=\"'<!--'\"/>\n"),
        ("a.vue", "<template>{{ \"<script>\" }}</template>\n"),
        ("a.vue", "<style>/* it's <script> */</style>\n"),
        ("a.vue", "<readme>Add a <script> tag.</readme>\n"),
        (
            "a.vue",
            "<documentation>\nit's\n<script>\n ...\n</script>\n</documentation>\n",
        ),
        (
            "a.astro",
            "<Code>{`\n<script>\n ...\n</script>\n`}</Code>\n",
        ),
        (
            "a.astro",
            "<Code code={dedent`\n  <script>\n ...\n</script>`} />\n",
        ),
        (
            "a.vue",
            "<docs>\n<script>\nimport ...\n</script>\n</docs>\n",
        ),
        ("a.svelte", "<Code>{\"<script>\"} opens</Code>\n"),
        ("a.svelte", "<Code code={`<script>\n ...\n</script>`} />\n"),
        ("a.svelte", "<Code code={'<script>'} />\n"),
        ("a.astro", "---\nconst a = `\n---\nb\n---\n`;\n---\n"),
        ("a.svelte", "<p title=\"<!--\">x</p>\n"),
        ("a.svelte", "<!-- the <script> tag -->\n"),
        ("a.svelte", "<!-- the <script tag -->\n"),
        (
            "a.astro",
            "<script type=\"text/partytown\">let a = 1</script>\n",
        ),
        (
            "a.astro",
            "<script type=\"text/template\"><b>it's</b></script>\n",
        ),
        ("a.vue", "<script data-x=it's>let a = 1</script>\n"),
        (
            "a.astro",
            "---\n// The <script> below wires the menu.\n---\n",
        ),
        ("a.svelte", "<p>it's <!-- not closed</p>\n"),
        (
            "a.astro",
            "<script define:vars={{ big: items.filter((x) => x > 1) }}>big()</script>\n",
        ),
        (
            "a.astro",
            "<script define:vars={{ s: `it's` }}>s()</script>\n",
        ),
        (
            "a.astro",
            "<script define:vars={{ s: `a ${b ? `}` : \"}\"} c` }}>s()</script>\n",
        ),
        (
            "a.astro",
            "<script is:inline src={u} />\n<p>it's a <b>b</b></p>\n",
        ),
        (
            "a.astro",
            "<script type=\"application/ld+json\" set:html={JSON.stringify(a)} />\n",
        ),
        (
            "a.astro",
            "<Script src=\"/a.js\" />\n<script-loader>it's</script-loader>\n",
        ),
        ("a.astro", "{/* <script>old( </script> */}\n"),
        (
            "a.astro",
            "---\nconst a = \"x\"; // strips the \"<!--\" marker\n---\n",
        ),
        (
            "a.astro",
            "---\nconst a = \"<script>\";\n---\n<p>it's</p>\n",
        ),
    ] {
        assert_eq!(imports(name, &format!("{before}{SIDE}")), ["./side"]);
        let windows = format!("{before}{SIDE}").replace('\n', "\r\n");
        assert_eq!(imports(name, &windows), ["./side"]);
    }
}

#[test]
fn a_script_between_two_marks_that_look_like_a_comment_is_read() {
    let page = format!("<p title=\"<!--\">x</p>\n{SIDE}<!-- the end -->\n");
    assert_eq!(imports("a.vue", &page), ["./side"]);
}

#[test]
fn a_string_that_looks_like_a_comment_hides_no_script() {
    for tag in ["<script>", "<script type=\"text/x\">"] {
        let page = format!(
            "{tag}const a = \"<!--\";</script>\n<script setup>import {{ t }} from \"./side\"; const b = \"-->\"; t()</script>\n"
        );
        assert_eq!(imports("a.vue", &page), ["./side"]);
    }
}

#[test]
fn a_script_in_a_comment_is_not_read() {
    for (name, page) in [
        (
            "a.vue",
            "<!-- <script>import x from \"./gone\"</script> -->\n",
        ),
        (
            "a.svelte",
            "<p class=\"a\">b</p> <!--\n<script>import x from \"./gone\"</script>\n-->\n",
        ),
        (
            "a.astro",
            "{/* <script>import x from \"./gone\"</script> */}\n",
        ),
    ] {
        assert_eq!(imports(name, &format!("{page}{SIDE}")), ["./side"]);
    }
}

#[test]
fn marks_that_never_close_take_little_work() {
    let line = |name: &str, mark: &str, count: usize, run: &dyn Fn(&str)| {
        run(&mark.repeat(30_000));
        let text = |count| mark.repeat(count);
        crate::growth::in_a_straight_line(&format!("{name} {mark:?}"), count, text, |text| {
            run(text);
        });
    };
    for mark in [
        "<script ",
        "<script a=\"",
        "<script a=`",
        "<script {",
        "<script a={`${",
        "<script>",
        "<!-- <script> ",
        "{@html `<script>` } ",
        "{/* <script a=",
        "<script a={ \"",
        "{ \"",
        "<!-- the <script> tag -->",
        "={`",
        "{@html \"<script>a b\"}\n",
        "\n<a",
    ] {
        let count = 40_000_usize.div_euclid(mark.len());
        for name in ["a.vue", "a.astro"] {
            line(name, mark, count, &|text| drop(read(name, text)));
            line(name, mark, count, &|text| {
                drop(read(name, &format!("<script {text}")));
            });
        }
        line("a page", mark, count, &|text| {
            drop(super::super::html::page(Path::new("a.html"), text));
        });
    }
    let prose = "import it (see below) in the entry file.\n\n";
    line("a.mdx", prose, 20_000, &|text| {
        assert_eq!(read("a.mdx", text).broken, None);
    });
    line("a.mdx", "export const a = (\n\n", 20_000, &|text| {
        assert!(read("a.mdx", text).broken.is_some());
    });
}

#[test]
fn a_script_of_an_unknown_kind_is_read_when_it_is_code() {
    for tag in ["type=\"text/partytown\"", "type={kind}"] {
        let page = SIDE.replace("<script", &format!("<script {tag}"));
        assert_eq!(imports("a.astro", &page), ["./side"]);
    }
}

#[test]
fn frontmatter_may_follow_a_comment() {
    let page = "<!-- it's --- old -->\n---\nimport \"./side\";\n---\n<p>1</p>\n";
    assert_eq!(imports("a.astro", page), ["./side"]);
}

#[test]
fn a_script_that_does_not_parse_is_told() {
    for (name, source) in [
        ("a.vue", "<script>let = (</script>"),
        ("a.vue", "<script lang=\"ts\">let = (</script>"),
        (
            "a.svelte",
            "<script>import { t } from \"./side\"; t(;</script>",
        ),
        ("a.astro", "---\nlet = (\n---\n<p>a</p>\n"),
        ("a.astro", "<script>let = (</script>"),
        ("a.vue", "<script>import \"./side\";\n<p>{never</p>\n"),
        ("a.mdx", "import { t } from \"./side\" oops(\n"),
        (
            "a.mdx",
            "export const a = lazy(async () => {\n\n  await import(\"./side\"\n});\n",
        ),
        (
            "a.ts",
            "import a from \"a\";\n/* never closed\nimport { t } from \"./side\";\n",
        ),
        (
            "a.ts",
            "import a from \"a\";\n\"never closed\nimport { t } from './side';\n",
        ),
        (
            "a.vue",
            "<script>import a from \"a\";\n# no\nimport { t } from './side';</script>",
        ),
        ("a.mdx", "import t from \"./side\" oops(\n"),
        ("a.mdx", "export const { a } = load(import(\"./side\")\n"),
        ("a.mdx", "export default wrap(import(\"./side\")\n"),
    ] {
        assert!(read(name, source).broken.is_some(), "{source}");
    }
}

#[test]
fn an_import_in_an_html_comment_of_mdx_is_no_code() {
    let source = "import t from \"./side\";\n\n<!-- Assume:\nimport 'package:a/a.dart' as b;\n\nimport c from \"./lost\";\n-->\n\nimport d from \"./last\";\n";
    for text in [source.to_owned(), source.replace('\n', "\r\n")] {
        assert_eq!(read("a.mdx", &text).broken, None);
        assert_eq!(imports("a.mdx", &text), ["./last", "./side"]);
    }
    let open = "<!-- a\n\nimport t from \"./side\";\n";
    assert_eq!(imports("a.mdx", open), ["./side"]);
}

#[test]
fn an_mdx_block_goes_on_over_blank_lines() {
    let lazy = "export const Lazy = lazy(async () => {\n  const a = 1;\n\n  return import(\"./side\");\n});\n";
    let prose = "import it (see below) first.\n\nexport settings to a file.\n\n";
    let wrapped = "To use it you\nimport it from \"./util\" and then call it.\n\n";
    let inline = "```npm i```\n\n";
    let list = "import {\n  a,\n\n  b,\n} from \"./side\";\n";
    let fenced = "```js\nimport \"./example\";\n```\n\n";
    for source in [
        lazy.to_owned(),
        format!("{wrapped}{lazy}"),
        format!("{inline}{inline}{lazy}"),
        list.to_owned(),
        format!("{prose}{list}\n{fenced}"),
        format!("{prose}{fenced}{lazy}\nThe end.\n"),
        format!("{lazy}\n{prose}{fenced}"),
    ] {
        assert_eq!(imports("a.mdx", &source), ["./side"]);
        assert_eq!(imports("a.mdx", &source.replace('\n', "\r\n")), ["./side"]);
    }
}

#[test]
fn mdx_text_that_looks_like_code_is_no_code() {
    for text in [
        "{/*\nimport Old from \"./old\"\n*/}\n\n",
        "<CodeBlock>{`\nimport a from \"a\"\n...\n`}</CodeBlock>\n\n",
        "- ```js\n  import { a } from \"a\" ...\n  ```\n\n",
        "1. ```bash\n   npm i\n   ```\n\n",
        "export type definitions: see below\n\n",
        "export class names (see below)\n\n",
        "import * as React style\n\n",
        "```md\n> ```bash\n> npm i\n> ```\n```\n\n",
        "```diff\n> ```\n```\n\n",
        "<A>\n\n\t```js\n  import foo from \"foo\"\n\t```\n\n</A>\n\n",
        "<A>\n\n\t```js\nimport foo from \"foo\" ...\n\t```\n\n</A>\n\n",
        "1. ```bash\n   ```\n   ```\n\n",
        "export { a, b } in one go.\n\n",
        "> ```bash\n> npm i\n> ```\n\n",
        "- > ~~~\n  > npm i\n  > ~~~\n\n",
        "- ```js\n  let a\n\n",
        "export settings (such as the theme) to a file.\n\n",
        "\u{feff}",
    ] {
        let page = format!("{text}import{{t}}from\"./side\"\n\n# Title\n");
        assert_eq!(imports("a.mdx", &page), ["./side"]);
        let page = format!("{page}\n```js\nx\n```\n");
        assert_eq!(imports("a.mdx", &page), ["./side"]);
    }
    let list = "  { name: \"a\", say: \"it's (\" },\n\n".repeat(2000);
    let page = format!("export const list = [\n{list}];\n\nimport {{ t }} from \"./side\"\n");
    assert_eq!(imports("a.mdx", &page), ["./side"]);
    let page = "import a from \"./side\"\n/* one\n\n two */\nimport { t } from \"./side\"\n";
    assert_eq!(imports("a.mdx", page), ["./side"]);
}

#[test]
fn files_that_only_the_markup_names_are_told() {
    for (name, source) in [
        ("a.vue", "<script src=\"./side\"></script>"),
        (
            "a.astro",
            "<body><script defer src='./side'></script></body>",
        ),
        ("a.svelte", "<p>{import(/* @vite-ignore */ './side')}</p>"),
        ("a.astro", "<script data-a='a>b' src={'./side'}></script>"),
        ("a.vue", "<img :src=\"require('./side').t()\">"),
        (
            "a.svelte",
            "{#await import(\"./side\") then m}{m.t}{/await}",
        ),
        ("a.vue", "<a @click=\"import('./side')\">b</a>"),
        (
            "a.vue",
            "<script lang=\"coffee\">import { t } from './side'\nt = -> it's</script>",
        ),
        (
            "a.mdx",
            "<A load={() => import(\"./side\")} />\n\n```js\nimport \"./example\"\n```\n",
        ),
    ] {
        let named: Vec<String> = read(name, source)
            .named
            .into_iter()
            .map(|(_, file)| file)
            .collect();
        assert_eq!(named, ["./side"], "{source}");
    }
    let named = read("a.svelte", "{#await import('$lib/a.js') then m}{/await}").named;
    assert_eq!(named, [(16, "$lib/a.js".to_owned())]);
    let known = read("a.vue", "<script>import { t } from \"./side\"</script>");
    assert_eq!(known.named, Vec::new());
}

#[test]
fn text_in_strings_and_comments_is_not_nested() {
    let page = "<br>".repeat(1100);
    let notes = "// 1( one\n".repeat(1100);
    let page = format!("---\nconst a = `{page}`;\n{notes}import {{ t }} from \"./side\";\n---\n");
    assert_eq!(imports("a.astro", &page), ["./side"]);
    let page = "g(a.replace(/\\//g, 'x'));\n".repeat(1100);
    let page = format!("<script>\n{page}import {{ t }} from \"./side\";\n</script>\n");
    assert_eq!(imports("a.vue", &page), ["./side"]);
    let nested = format!(
        "---\nconst a = {}1{};\n---\n",
        "(".repeat(20_100),
        ")".repeat(20_100)
    );
    assert!(read("a.astro", &nested).broken.is_some());
}

#[test]
fn errors_that_the_reader_gets_over_are_no_reason() {
    for source in [
        "const a = 1; // fine\nconst a = 2;\n/* end */\n",
        "\"use strict\";\n// b\n",
        "#!/usr/bin/env node\nreturn;\n;\n\u{c}\u{a0}",
        "",
    ] {
        assert_eq!(read("a.js", source).broken, None, "{source}");
    }
}

#[test]
fn offsets_survive_wide_characters() {
    let source =
        "<p>\u{1f600}\u{e9}</p>\n<script>\nimport a from \"./a\"\n</script>\n<p>\u{e9}</p>";
    let module = read("a.vue", source);
    assert_eq!(module.broken, None);
    let at = module
        .imports
        .first()
        .map(|found| module.line_col(found.pos).0);
    assert_eq!(at, Some(3));
}

#[test]
fn marks_pair_only_with_what_follows_them() {
    let old = "<!-- it's <script>import \"./old\"</script> -->\n";
    for (name, before) in [
        ("a.vue", "<script>const a = \"<!--\";</script>\n"),
        ("a.vue", "<p title=\"<!--\">x</p>\n"),
        ("a.svelte", "{\"<script>\"}\n<!-- the <script> tag -->\n"),
        ("a.astro", "---\nconst a = \"<!--\";\n---\n"),
    ] {
        assert_eq!(imports(name, &format!("{before}{old}{SIDE}")), ["./side"]);
    }
}

#[test]
fn markup_with_closing_tags_and_apostrophes_is_not_nested() {
    let rows = [
        "<li><b>x</b></li>",
        "<li><b>don't</b></li>",
        "<li><A b={c}/><i>x</i></li>",
        "{a && <b>don't</b>}",
        "<a><i>https://example.com</i></a>",
    ];
    for row in rows {
        let rows = format!("{row}\n").repeat(1001);
        let source = format!(
            "<script lang=\"tsx\">\nimport './side.js'\nexport const a = <ul>\n{rows}</ul>;\n</script>\n"
        );
        assert_eq!(imports("a.vue", &source), ["./side.js"], "{row}");
    }
}

#[test]
fn code_after_a_closing_tag_is_still_seen_as_nested() {
    let (open, close) = ("(".repeat(20_100), ")".repeat(20_100));
    for before in ["", "<b></b>", "<b c={d}/>", "don't"] {
        let source = format!("---\nconst a = <a>{before}{{{open}1{close}}}</a>;\n---\n");
        let module = read("a.astro", &source);
        let told = module.broken.unwrap_or_default();
        assert_eq!(told, "it is nested more than 20000 levels deep", "{before}");
    }
}

#[test]
fn a_closing_tag_in_a_value_hides_no_name() {
    let source = "<A b={<i>x</i>} c={d} />\n\n<B b={<i/>} c=\"/\" />\n\nimport './side.js'\n";
    assert_eq!(imports("a.mdx", source), ["./side.js"]);
}

#[test]
fn a_fence_ends_where_its_list_or_quote_ends() {
    let used = "import { u } from './used.js'\n";
    let pages = [
        format!("* * *\n\n  ```sh\nnpm i\n  ```\n\n{used}\n  ```js\n  a\n  ```\n"),
        format!("- - -\n\n  ```sh\nnpm i\n  ```\n\n{used}\n  ```js\n  a\n  ```\n"),
        format!("text\n   2. ```sh\n\n{used}\n10) ```sh\n    ```\n"),
        format!("    > ```sh\n ```\n\nimport './text.js'\n\n```\n\n{used}"),
        format!("- \n\n   ```\n\nimport './text.js'\n{{}}\n   ```\n\n{used}"),
        format!(" * a\na\n==\n\n      ~~~\n\n{used}"),
        format!("- a\n\n  - b\n\n    ```\n  c\n\n{used}\n"),
        format!("1. a\n\n   ```sh\n   npm i\n   ```\n\n{used}"),
    ];
    for page in pages {
        assert_eq!(imports("a.mdx", &page), ["./used.js"], "\n{page}");
        let windows = page.replace('\n', "\r\n");
        assert_eq!(imports("a.mdx", &windows), ["./used.js"], "\n{page}");
    }
}

#[test]
fn a_line_of_a_paragraph_is_no_code() {
    for before in [
        "To use the button, first",
        "- a",
        "> a",
        "<b>x</b>",
        "a <b/>",
        "a\n1.",
    ] {
        for line in [
            "import { Button } from the package and render it.",
            "export function getStaticProps() to load data.",
        ] {
            let page = format!("import './side.js'\n\n{before}\n{line}\n");
            assert_eq!(imports("a.mdx", &page), ["./side.js"], "\n{page}");
        }
    }
    for before in ["", "# a\n", "{1}\n", "<b/>\n", "* * *\n", "a\n\n"] {
        let page = format!("{before}import {{ Button }} from the package.\n");
        assert!(read("a.mdx", &page).broken.is_some(), "\n{page}");
    }
}

#[test]
fn a_mark_in_a_custom_block_hides_no_script() {
    for mark in ["<!--", "{/*", "{`", "<style>", "--> <!-- a"] {
        let page = format!(
            "<docs>\nuse {mark} to open\n</docs>\n<script>\nimport './side.js'\n</script>\n<!-- end -->\n<style>\n/* */`}}\n</style>\n"
        );
        assert_eq!(imports("a.vue", &page), ["./side.js"], "\n{page}");
    }
}

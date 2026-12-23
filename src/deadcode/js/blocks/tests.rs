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
        ("a.vue", "<script>import \"./side\";\n<p>never</b>\n"),
        ("a.mdx", "import { t } from \"./side\" oops(\n"),
        (
            "a.mdx",
            "export const a = lazy(async () => {\n\n  await import(\"./side\"\n});\n",
        ),
    ] {
        assert!(read(name, source).broken.is_some(), "{source}");
    }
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

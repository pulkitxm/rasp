use std::path::Path;
use std::process::Command;

use serde_json::Value;

const SVELTE: &str = r#"{"dependencies":{"svelte-i18n":"4"}}"#;
const VUE: &str = r#"{"dependencies":{"vue-i18n":"9"}}"#;
const REACT: &str = r#"{"dependencies":{"react-i18next":"15"}}"#;

struct Extracted {
    file: String,
    catalog: Value,
    said: String,
}

fn rasp(root: &Path, args: &[&str]) -> (String, Option<i32>) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("i18n")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let said = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
    (said, output.status.code())
}

fn project(package: &str, catalog: &str, name: &str, text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("locales")).unwrap();
    std::fs::write(dir.path().join("package.json"), package).unwrap();
    std::fs::write(dir.path().join("locales/en.json"), catalog).unwrap();
    std::fs::write(dir.path().join(name), text).unwrap();
    dir
}

fn extract(package: &str, catalog: &str, name: &str, text: &str) -> Extracted {
    let dir = project(package, catalog, name, text);
    let (said, code) = rasp(dir.path(), &["extract", "--write"]);
    assert_eq!(code, Some(0), "{said}");
    let catalog = std::fs::read_to_string(dir.path().join("locales/en.json")).unwrap();
    Extracted {
        file: std::fs::read_to_string(dir.path().join(name)).unwrap(),
        catalog: serde_json::from_str(&catalog).unwrap(),
        said,
    }
}

#[test]
fn the_code_of_a_svelte_template_stays() {
    for (before, after) in [
        (
            "{#each items as { id, name }, i (id)}<li>{name}</li>{/each}",
            "",
        ),
        (r#"<p>{format({ value: 1 }, "long name")}</p>"#, ""),
        (
            r#"<button onclick={() => title = "Hello world"}>Go</button>"#,
            r#"<button onclick={() => title = "Hello world"}>{$_("a.go")}</button>"#,
        ),
        (
            r#"<A b={{ c: "}" }} title="Go" {...rest} {@attach (n) => { n.title = "No way" }} />"#,
            r#"<A b={{ c: "}" }} title={$_("a.go")} {...rest} {@attach (n) => { n.title = "No way" }} />"#,
        ),
        (
            "{text.replace(/[}/]/g, '} no')} {`a ${b({ c: `}` })} no`} {a /* } no */}<b>Go</b>",
            r#"{text.replace(/[}/]/g, '} no')} {`a ${b({ c: `}` })} no`} {a /* } no */}<b>{$_("a.go")}</b>"#,
        ),
        (
            "{key / 2}{a++ / 2} and {(b) / 2}<i>Go</i>",
            r#"{key / 2}{a++ / 2} {$_("a.and")} {(b) / 2}<i>{$_("a.go")}</i>"#,
        ),
        (
            "{#if /^}$/.test(a)}<i>Go</i>{:else if b}{@html c({})}{/if}",
            r#"{#if /^}$/.test(a)}<i>{$_("a.go")}</i>{:else if b}{@html c({})}{/if}"#,
        ),
        (
            r#"<p class="a {b ? 'x' : "y z"}" title="Hi {a}">Go</p>"#,
            r#"<p class="a {b ? 'x' : "y z"}" title="Hi {a}">{$_("a.go")}</p>"#,
        ),
        (
            "<script>\n  // a } and a <p>No</p>\n  const a = '<p>No</p>';\n</script>\n<!-- <script> --><p>Go</p>\n<style>p { color: red }</style>",
            "<script>\n  // a } and a <p>No</p>\n  const a = '<p>No</p>';\n</script>\n<!-- <script> --><p>{$_(\"a.go\")}</p>\n<style>p { color: red }</style>",
        ),
        (
            "<code>a<code>b</code>no</code><codes>Go</codes>",
            "<code>a<code>b</code>no</code><codes>{$_(\"a.go\")}</codes>",
        ),
    ] {
        let found = extract(SVELTE, r#"{"x":"X"}"#, "A.svelte", before);
        let after = if after.is_empty() { before } else { after };
        assert_eq!(found.file, after, "{}", found.said);
        let keys: Vec<&String> = found.catalog["a"]
            .as_object()
            .map_or_else(Vec::new, |keys| keys.keys().collect());
        assert!(
            keys.iter().all(|key| ["go", "and"].contains(&key.as_str())),
            "{keys:?}"
        );
    }
}

#[test]
fn a_template_that_cannot_be_read_is_named_and_stays() {
    for (package, name, text) in [
        (SVELTE, "A.svelte", "<p>Hello there</p>{a({ b: 1 )}"),
        (SVELTE, "A.svelte", "<p>Hello there</p>{a b}"),
        (SVELTE, "A.svelte", "<p>Hello there</p><p title=\"Hi"),
        (
            VUE,
            "A.vue",
            "<template>\n<p>Hello there</p>{{ a }\n</template>\n",
        ),
        (VUE, "A.vue", "<template>\n<p>Hello there</p>\n"),
    ] {
        let found = extract(package, r#"{"x":"X"}"#, name, text);
        assert_eq!(found.file, text, "{}", found.said);
        assert_eq!(found.catalog.as_object().unwrap().len(), 1);
        let named = format!("! skipped {name}: ");
        assert!(found.said.contains(&named), "{}", found.said);
        let dir = project(package, "{}", name, text);
        let (said, code) = rasp(dir.path(), &["extract", "--check"]);
        assert_eq!(code, Some(2), "{said}");
    }
}

#[test]
fn the_script_of_a_vue_file_stays() {
    let script = "<script>\n// renders a <template> with slots\nexport default { name: 'Top', a: '</template>' }\n</script>\n";
    for (before, after) in [
        (
            format!("{script}<template>\n  <div>Hi all</div>\n</template>\n"),
            format!("{script}<template>\n  <div>{{{{ $t('a.hiAll') }}}}</div>\n</template>\n"),
        ),
        (
            format!(
                "<!-- <template>No</template> -->\n<template>\n  <B><template #c=\"{{ d }}\">Hi {{{{ d }}}} {{{{ e({{ f: 1 }}) }}}}</template></B>\n</template>\n{script}<docs>\n<template>No</template>\n</docs>\n"
            ),
            format!(
                "<!-- <template>No</template> -->\n<template>\n  <B><template #c=\"{{ d }}\">{{{{ $t('a.hi', {{ d }}) }}}} {{{{ e({{ f: 1 }}) }}}}</template></B>\n</template>\n{script}<docs>\n<template>No</template>\n</docs>\n"
            ),
        ),
    ] {
        let found = extract(VUE, r#"{"x":"X"}"#, "A.vue", &before);
        assert_eq!(found.file, after, "{}", found.said);
    }
}

#[test]
fn a_pug_template_is_named_and_stays() {
    let pug = "<template lang=\"pug\">\ndiv\n  p Hello world\n</template>\n";
    let found = extract(VUE, r#"{"x":"X"}"#, "Pug.vue", pug);
    assert_eq!(found.file, pug, "{}", found.said);
    assert_eq!(found.catalog.as_object().unwrap().len(), 1);
    let named = "! skipped Pug.vue: its template is written in pug";
    assert!(found.said.contains(named), "{}", found.said);
    let html = "<template lang=\"html\"><p>Hi</p></template>\n";
    let found = extract(VUE, "{}", "A.vue", html);
    assert!(found.file.contains("$t('a.hi')"), "{}", found.file);
}

#[test]
fn text_below_v_pre_stays() {
    let before = "<template>\n  <p v-pre>Raw {{ word }} here<p>No</p> {{ </p>\n  <img v-pre alt=\"No\"><p>Yes</p>\n</template>\n";
    let found = extract(VUE, r#"{"x":"X"}"#, "Pre.vue", before);
    let after = before.replace("Yes", "{{ $t('pre.yes') }}");
    assert_eq!(found.file, after, "{}", found.said);
}

#[test]
fn a_key_with_quotes_is_written_as_one_string() {
    let catalog = r#"{"Don't \"go\" &amp; {a}}":"Stay here"}"#;
    let vue = "<template><p title=\"Stay here\">Stay here</p></template>\n";
    let found = extract(VUE, catalog, "A.vue", vue);
    let key = r"$t('Don\'t \u0022go\u0022 \u0026amp; {a\u007d}')";
    let after = format!("<template><p :title=\"{key}\">{{{{ {key} }}}}</p></template>\n");
    assert_eq!(found.file, after, "{}", found.said);
    let jsx = "export const A = () => <p>Stay here</p>;\n";
    let found = extract(REACT, catalog, "A.jsx", jsx);
    let key = r#"{t("Don't \"go\" &amp; {a}}")}"#;
    assert_eq!(found.file, jsx.replace("Stay here", key), "{}", found.said);
}

#[test]
fn a_t_that_is_something_else_is_not_called() {
    for (code, other) in [
        (
            "import { t } from './i18n';\nexport const Tags = ({ tags }) => <ul>{tags.map((t) => <li key={t.id}>@</li>)}</ul>;\n",
            true,
        ),
        (
            "export const Tags = ({ tags }) => <ul>{tags.map((t) => <li key={t}>@</li>)}</ul>;\n",
            true,
        ),
        (
            "export const Tags = ({ tags }) => <ul>{tags.map(([t, n]) => <li key={n}>@</li>)}</ul>;\n",
            true,
        ),
        (
            "export function A({ tags }) { const out = []; for (const t of tags) { out.push(<p>@</p>); } return out; }\n",
            true,
        ),
        (
            "export function A() { const t = 5; return <p>@</p>; }\n",
            true,
        ),
        (
            "export function A() { const t = useTheme(); return <p style={t.text}>@</p>; }\n",
            true,
        ),
        (
            "export function A() { try { b(); } catch (t) { return <p>@</p>; } }\n",
            true,
        ),
        (
            "import * as t from './types';\nexport const A = () => <p>@</p>;\n",
            true,
        ),
        (
            "import { t } from './i18n';\nexport const A = ({ tags }) => <p title={tags.map((t) => t.id)}>@</p>;\n",
            false,
        ),
        (
            "import { t } from './i18n';\nexport const A = () => <p>@</p>;\n",
            false,
        ),
        ("export const A = () => <p>@</p>;\n", false),
        ("export const A = ({ t }) => <p>@</p>;\n", false),
        ("export const a = (t) => <p title={t('x')}>@</p>;\n", false),
        ("export const a = (t: TFunction) => <p>@</p>;\n", false),
        (
            "export function A() { const { t } = useOurTranslation(); return <p>@</p>; }\n",
            false,
        ),
        (
            "export function A() { const [t] = useTranslation(); return <p>@</p>; }\n",
            false,
        ),
        (
            "type t = string;\nexport const A = () => <p>@</p>;\n",
            false,
        ),
    ] {
        let before = code.replace('@', "Delete tag");
        let found = extract(REACT, r#"{"x":"X"}"#, "tags.tsx", &before);
        if other {
            assert_eq!(found.file, before, "{}", found.said);
            let named = "t is not the translation function here, so extract `Delete tag` by hand";
            assert!(found.said.contains(named), "{code}{}", found.said);
            assert_eq!(found.catalog.as_object().unwrap().len(), 1, "{code}");
        } else {
            let after = code.replace('@', r#"{t("tags.deleteTag")}"#);
            assert_eq!(found.file, after, "{}", found.said);
        }
    }
}

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

type Places = BTreeMap<String, Vec<String>>;

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new(rule: &str, options: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(status.success());
        let config = format!(
            "[lint.javascript]\nplugins = []\n\n[lint.javascript.categories]\ncorrectness = \"off\"\n\n[lint.javascript.rules]\n\"biome/{}\" = {{ level = \"error\"{options} }}\n",
            kebab(rule)
        );
        std::fs::write(root.join("rasp.toml"), config).unwrap();
        Self { _dir: dir, root }
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap()
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn lint(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap()
    }

    fn found(&self) -> Places {
        let output = self.lint(&["--format", "json"]);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!("{error}: {}", String::from_utf8_lossy(&output.stderr));
        });
        let mut places = Places::new();
        for item in report["diagnostics"].as_array().unwrap() {
            let file = item["path"].as_str().unwrap().replace('\\', "/");
            places
                .entry(file)
                .or_default()
                .push(format!("{}:{}", item["line"], item["column"]));
        }
        for places in places.values_mut() {
            places.sort();
        }
        places
    }
}

fn kebab(rule: &str) -> String {
    rule.chars()
        .flat_map(|letter| {
            let dash = letter.is_ascii_uppercase().then_some('-');
            dash.into_iter().chain([letter.to_ascii_lowercase()])
        })
        .collect()
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/biome-rules")
}

fn copy(from: &Path, name: &str, repo: &Repo) {
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let own = path.file_name().unwrap().to_str().unwrap();
        let name = format!("{name}{own}");
        if path.is_dir() {
            copy(&path, &format!("{name}/"), repo);
        } else {
            let text = std::fs::read_to_string(&path).unwrap();
            repo.write(&name, &text.replace("\r\n", "\n"));
        }
    }
}

#[test]
fn every_copied_rule_finds_what_biome_finds_in_its_own_examples() {
    let expected = std::fs::read_to_string(fixtures().join("expected.json")).unwrap();
    let expected: BTreeMap<String, Places> = serde_json::from_str(&expected).unwrap();
    assert_eq!(expected.len(), 76);
    let mut others = Vec::new();
    for (rule, mut places) in expected {
        let repo = Repo::new(&rule, "");
        copy(&fixtures().join(&rule), "", &repo);
        for places in places.values_mut() {
            places.sort();
        }
        assert!(!places.is_empty(), "{rule}");
        let found = repo.found();
        if found != places {
            others.push(format!(
                "{rule}\n  found    {found:?}\n  expected {places:?}"
            ));
        }
    }
    assert!(others.is_empty(), "{}", others.join("\n"));
}

#[test]
fn a_fix_that_can_change_what_code_does_is_only_a_suggestion() {
    for (rule, file, before, after) in [
        (
            "noGlobalDirnameFilename",
            "a.ts",
            "export const here = __dirname;\n",
            "export const here = import.meta.dirname;\n",
        ),
        (
            "noUnnecessaryTemplateExpression",
            "a.js",
            "export const text = `\\0${\"a\"}1`;\n",
            "export const text = \"\\0a1\";\n",
        ),
        (
            "noUselessContinue",
            "a.js",
            "for (const shop of shops) {\n  try {\n    open(shop);\n  } finally {\n    continue;\n  }\n}\n",
            "finally {",
        ),
        (
            "useSimpleNumberKeys",
            "a.js",
            "export const prices = { 9007199254740993n: 1, 0o10: 2 };\n",
            "{ 9007199254740993: 1, 8: 2 }",
        ),
        (
            "useStrictMode",
            "a.cjs",
            "total = 1;\n",
            "\"use strict\";\ntotal = 1;\n",
        ),
        (
            "noUnusedTemplateLiteral",
            "a.js",
            "`use client`;\nexport const total = 1;\n",
            "\"use client\";\nexport const total = 1;\n",
        ),
        (
            "noProcessGlobal",
            "a.js",
            "module.exports = process.argv;\n",
            "import process from \"node:process\";",
        ),
        (
            "useArrowFunction",
            "a.js",
            "const Shop = function () {};\nexport const shop = new Shop();\n",
            "const Shop = () => {};\nexport const shop = new Shop();\n",
        ),
        (
            "useExportType",
            "a.ts",
            "export { type Shop } from \"./shop\";\n",
            "export type { Shop } from \"./shop\";\n",
        ),
        (
            "useStaticResponseMethods",
            "a.js",
            "export const go = () =>\n  new Response(null, { status: 302, headers: { location: \"https://shop.example/\" } });\n",
            "Response.redirect(\"https://shop.example/\", 302)",
        ),
        (
            "noUselessElse",
            "a.js",
            "export function f(a) {\n  if (a) {\n    return 1;\n  } else {\n    const b = 2;\n    return b;\n  }\n}\n",
            "  }\n    const b = 2;\n    return b;\n}\n",
        ),
        (
            "useNumberNamespace",
            "a.js",
            "export const low = () => -Infinity;\n",
            "export const low = () => Number.NEGATIVE_INFINITY;\n",
        ),
        (
            "useLiteralKeys",
            "a.js",
            "export const open = shop[\"open\"];\n",
            "export const open = shop.open;\n",
        ),
        (
            "useLowercaseTestTitle",
            "a.test.js",
            "test(\"É and é\", () => {});\n",
            "test(\"é and é\", () => {});\n",
        ),
        (
            "useNodeAssertStrict",
            "a.ts",
            "import assert from \"node:assert\";\nassert.equal(1, \"1\");\n",
            "import assert from \"node:assert/strict\";\nassert.equal(1, \"1\");\n",
        ),
    ] {
        let repo = Repo::new(rule, "");
        repo.write(file, before);
        drop(repo.lint(&["--fix"]));
        assert_eq!(repo.read(file), before, "{rule}");
        drop(repo.lint(&["--fix", "--fix-suggestions"]));
        let text = repo.read(file);
        assert!(text != before && text.contains(after), "{rule}\n{text}");
    }
    let repo = Repo::new("noRedundantUseStrict", "");
    let text = "\"use strict\";\nmodule.exports = () => this;\n";
    repo.write("a.js", text);
    drop(repo.lint(&["--fix"]));
    assert_eq!(repo.read("a.js"), text);
}

#[test]
fn a_fix_that_would_no_longer_parse_is_not_offered() {
    for (rule, text) in [
        (
            "useWhile",
            "for (; more() // there is more\n;) {\n  work();\n}\n",
        ),
        (
            "useArrowFunction",
            "run(function (shop) // the shop\n{\n  return 1;\n});\n",
        ),
        ("useLiteralKeys", "export const shop = { ['a\"b']: 1 };\n"),
        ("useLiteralKeys", "1['toString']();\n"),
        (
            "useMathMinMax",
            "export const most = one > two // both\n  ? one // first\n  : two;\n",
        ),
        (
            "useOptionalChain",
            "export const text = (shop || {}).sign`open`;\n",
        ),
        (
            "noUnnecessaryTemplateExpression",
            "exports.text = `\\0${\"1\"}`;\n",
        ),
    ] {
        let repo = Repo::new(rule, "");
        repo.write("a.js", text);
        for args in [&["--fix"][..], &["--fix", "--fix-suggestions"]] {
            let output = repo.lint(args);
            let said = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{rule}\n{said}");
            assert_eq!(repo.read("a.js"), text, "{rule}");
        }
    }
}

#[test]
fn a_fix_that_keeps_what_code_does_is_written_by_fix_alone() {
    for (rule, file, before, after) in [
        (
            "useWhile",
            "a.js",
            "let n = 9;\nfor (; n > 0; ) n -= 1;\n",
            "let n = 9;\nwhile (n > 0) n -= 1;\n",
        ),
        (
            "noUnusedTemplateLiteral",
            "a.js",
            "export const shop = `corner`;\n",
            "export const shop = \"corner\";\n",
        ),
        (
            "noOctalEscape",
            "a.cjs",
            "exports.bell = \"\\7a\";\n",
            "exports.bell = \"\\x07a\";\n",
        ),
        (
            "noOctalEscape",
            "a.cjs",
            "exports.bells = \"\\1\\2\\3\\4\\5\\6\\7\\1\\2\\3\\4\\5\";\n",
            "exports.bells = \"\\x01\\x02\\x03\\x04\\x05\\x06\\x07\\x01\\x02\\x03\\x04\\x05\";\n",
        ),
    ] {
        let repo = Repo::new(rule, "");
        repo.write(file, before);
        drop(repo.lint(&["--fix"]));
        assert_eq!(repo.read(file), after, "{rule}");
    }
}

#[test]
fn a_rel_is_written_behind_the_comment_of_the_last_attribute() {
    let repo = Repo::new("noBlankTarget", "");
    repo.write(
        "a.jsx",
        "export const shop = (\n  <a\n    href=\"//shop\"\n    target=\"_blank\" // opens a tab\n  >\n    shop\n  </a>\n);\n",
    );
    for _ in 0..2 {
        drop(repo.lint(&["--fix", "--fix-suggestions"]));
        assert_eq!(
            repo.read("a.jsx"),
            "export const shop = (\n  <a\n    href=\"//shop\"\n    target=\"_blank\" // opens a tab\nrel=\"noopener\"\n  >\n    shop\n  </a>\n);\n"
        );
    }
}

#[test]
fn an_else_after_a_switch_that_is_left_early_is_not_useless() {
    let repo = Repo::new("noUselessElse", "");
    let text = "export function f(a, k, z) {\n  if (a) {\n    switch (k) {\n      case 1:\n        if (z) break;\n        return 1;\n      default:\n        return 2;\n    }\n  } else {\n    log(k);\n  }\n  return 3;\n}\n";
    repo.write("left.js", text);
    let in_loop = text.replace("if (z) break;", "for (;;) { if (z) break; }");
    repo.write("loop.js", &in_loop);
    let found: Vec<String> = repo.found().into_keys().collect();
    assert_eq!(found, ["loop.js"]);
}

#[test]
fn a_secret_is_found_by_its_form_and_by_its_entropy() {
    let key = ["AKIA", "1234567890", "EXAMPLE"].concat();
    let random = ["q8Zr2LxN", "v7TfWc4K", "mJ1sYbHd", "G5pRe9Ua"].concat();
    let text = format!(
        "export const key = \"{key}\";\nexport const random = \"{random}\";\nexport const plain = \"hello world\";\n"
    );
    let repo = Repo::new("noSecrets", "");
    repo.write("a.ts", &text);
    assert_eq!(repo.found()["a.ts"], ["1:20", "2:23"]);
    let google = ["ya29.", &"a".repeat(30)].concat();
    repo.write("b.ts", &format!("export const google = \"{google}\";\n"));
    assert_eq!(repo.found()["b.ts"], ["1:23"]);
    let repo = Repo::new("noSecrets", ", entropyThreshold = 110");
    repo.write("a.ts", &text);
    assert_eq!(repo.found()["a.ts"], ["1:20"]);
}

#[test]
fn only_the_additional_asterisks_of_a_comment_are_removed() {
    for (before, after) in [
        (
            "/**\n\u{a0}** Shop\n */\nexport {};\n",
            "/**\n\u{a0}* Shop\n */\nexport {};\n",
        ),
        (
            "/**\n    ** Shop\n */\nexport {};\n",
            "/**\n    * Shop\n */\nexport {};\n",
        ),
        (
            "/**\n ** **Shop** open\n */\nexport {};\n",
            "/**\n * **Shop** open\n */\nexport {};\n",
        ),
        ("/** ** */\nexport {};\n", "/** */\nexport {};\n"),
        (
            "/**\n * The price:\n count * price\n 5 * 3\n */\nexport {};\n",
            "/**\n * The price:\n count * price\n 5 * 3\n */\nexport {};\n",
        ),
    ] {
        let repo = Repo::new("useSingleJsDocAsterisk", "");
        repo.write("a.js", before);
        let output = repo.lint(&["--fix", "--fix-suggestions"]);
        assert_eq!(repo.read("a.js"), after);
        assert!(output.status.success(), "{before}");
    }
}

#[test]
fn a_deprecated_export_is_found_through_every_way_a_package_exports_it() {
    let repo = Repo::new("noDeprecatedImports", "");
    for (name, text) in [
        (
            "node_modules/till/package.json",
            "{ \"name\": \"till\", \"types\": \"./index.d.ts\" }\n",
        ),
        (
            "node_modules/till/index.d.ts",
            "export * from \"./old\";\nexport { ring as sound } from \"./old\";\nexport declare function pay(): void;\n",
        ),
        (
            "node_modules/till/old.d.ts",
            "/** @deprecated */\nexport declare const bell: string;\n/** @deprecated Use pay. */\nexport declare function ring(): void;\n",
        ),
        (
            "node_modules/desk/package.json",
            "{ \"name\": \"desk\", \"types\": \"./index.d.ts\" }\n",
        ),
        (
            "node_modules/desk/index.d.ts",
            "export = Desk;\ndeclare namespace Desk {\n  /** @deprecated */\n  type Lamp = string;\n  type Chair = string;\n}\n",
        ),
        (
            "own.ts",
            "/** @deprecated */\nexport default class Old {}\n",
        ),
        (
            "a.ts",
            "import {\n  bell,\n  pay,\n  sound,\n} from \"till\";\nimport type {\n  Chair,\n  Lamp,\n} from \"desk\";\nimport Old from \"./own\";\nexport { bell, type Chair, type Lamp, Old, pay, sound };\n",
        ),
    ] {
        repo.write(name, text);
    }
    assert_eq!(repo.found()["a.ts"], ["10:8", "2:3", "4:3", "8:3"]);
}

#[test]
fn a_variable_of_a_turborepo_project_must_be_named_in_turbo_json() {
    let text = "export const key = process.env.SHOP_KEY;\n";
    let repo = Repo::new("noUndeclaredEnvVars", "");
    repo.write("apps/till/a.ts", text);
    assert!(repo.found().is_empty());
    repo.write("turbo.json", "{ \"tasks\": {} }\n");
    assert_eq!(repo.found()["apps/till/a.ts"], ["1:20"]);
    repo.write(
        "apps/till/turbo.json",
        "{ \"tasks\": { \"build\": { \"env\": [\"SHOP_*\"] } } }\n",
    );
    assert!(repo.found().is_empty());
}

#[test]
fn no_suggestion_swaps_code_for_code_that_does_something_else() {
    for (rule, text) in [
        (
            "useLiteralKeys",
            "export class Shop {\n  [\"constructor\"]() {\n    return 1;\n  }\n}\n",
        ),
        (
            "noFlatMapIdentity",
            "shops.flatMap(async (shop) => shop);\n",
        ),
        (
            "noFlatMapIdentity",
            "shops.flatMap(function* (shop) {\n  return shop;\n});\n",
        ),
        ("noDelete", "if (delete shop.sign && open) go();\n"),
        (
            "noStringCaseMismatch",
            "export const same = text.toUpperCase() === \"a\\tb\";\n",
        ),
    ] {
        let repo = Repo::new(rule, "");
        repo.write("a.js", text);
        drop(repo.lint(&["--fix", "--fix-suggestions"]));
        assert_eq!(repo.read("a.js"), text, "{rule}");
    }
}

#[test]
fn a_function_with_the_name_of_a_test_is_no_test() {
    let repo = Repo::new("noFocusedTests", "");
    let config = repo.read("rasp.toml");
    repo.write(
        "rasp.toml",
        &format!("{config}\"biome/no-skipped-tests\" = \"error\"\n"),
    );
    let own = "const fit = () => size();\nfit(\"box\", () => {});\nfunction xit() {}\nxit(\"box\", () => {});\n";
    repo.write("own.js", own);
    let imported = "import { fit, xtest } from \"@jest/globals\";\nfit(\"a\", () => {});\nxtest(\"b\", () => {});\n";
    repo.write("imported.js", imported);
    repo.write(
        "both.js",
        "import { fit, it } from \"@jest/globals\";\nfit(\"a\", () => {});\nit(\"b\", () => {});\n",
    );
    repo.write(
        "global.js",
        "fit(\"a\", () => {});\nxdescribe(\"b\", () => {});\nit.skip(\"c\", () => {});\n",
    );
    let found = repo.found();
    let places = ["own.js", "imported.js", "both.js", "global.js"].map(|file| {
        let places = found.get(file).map(Vec::as_slice).unwrap_or_default();
        places.join(" ")
    });
    assert_eq!(places, ["", "2:1 3:1", "2:1", "1:1 2:1 3:4"]);
    drop(repo.lint(&["--fix", "--fix-suggestions"]));
    assert_eq!(repo.read("own.js"), own);
    assert_eq!(repo.read("imported.js"), imported);
    assert_eq!(
        repo.read("both.js"),
        "import { fit, it } from \"@jest/globals\";\nit(\"a\", () => {});\nit(\"b\", () => {});\n"
    );
    assert_eq!(
        repo.read("global.js"),
        "it(\"a\", () => {});\ndescribe(\"b\", () => {});\nit(\"c\", () => {});\n"
    );
}

#[test]
fn a_suggestion_keeps_both_comments_around_an_else() {
    let repo = Repo::new("noUselessElse", "");
    let before = "function sell(open, closed) {\n  if (open) {\n    return 1;\n  }/* one */ else /* two */if (closed) {\n    return 2;\n  }\n}\n";
    repo.write("a.js", before);
    assert_eq!(repo.found()["a.js"].len(), 1);
    drop(repo.lint(&["--fix", "--fix-suggestions"]));
    assert_eq!(repo.read("a.js"), before);
}

#[test]
fn an_added_extension_leads_to_the_file_that_the_import_meant() {
    let repo = Repo::new("useImportExtensions", "");
    for name in [
        "lib/helpers.core.ts",
        "lib/helpers.ts",
        "lib/index.ts",
        "lib/shop.client.tsx",
        "lib/theme.css.ts",
        "lib/old.js",
    ] {
        repo.write(name, "export const a = 1;\n");
    }
    let imports = |names: [&str; 8]| names.map(|name| format!("import \"{name}\";\n")).concat();
    repo.write(
        "main.ts",
        &imports([
            "./lib/helpers.core.js",
            "./lib/helpers.core",
            "./lib/helpers.js",
            "./lib/helpers",
            "./lib",
            "./lib/shop.client",
            "./lib/theme.css",
            "./lib/old.js",
        ]),
    );
    drop(repo.lint(&["--fix", "--fix-suggestions"]));
    assert_eq!(
        repo.read("main.ts"),
        imports([
            "./lib/helpers.core.ts",
            "./lib/helpers.core.ts",
            "./lib/helpers.ts",
            "./lib/helpers.ts",
            "./lib/index.ts",
            "./lib/shop.client.tsx",
            "./lib/theme.css.ts",
            "./lib/old.js",
        ])
    );
}

#[test]
fn a_global_is_reported_when_the_config_denies_it() {
    let repo = Repo::new(
        "noRestrictedGlobals",
        ", deniedGlobals = { \"$\" = \"Import it.\" }",
    );
    copy(&fixtures().join("noRestrictedGlobals"), "", &repo);
    assert_eq!(repo.found()["additionalGlobal.js"], ["1:13"]);
}

#[test]
fn an_import_of_process_is_not_offered_for_a_member_of_global_this() {
    let repo = Repo::new("noProcessGlobal", "");
    let text = "run(globalThis.process.argv);\n";
    repo.write("a.js", text);
    drop(repo.lint(&["--fix", "--fix-suggestions"]));
    assert_eq!(repo.read("a.js"), text);
}

#[test]
fn a_js_file_with_jsx_is_read_too() {
    let repo = Repo::new("noSvgWithoutTitle", "");
    let text = "const sign = () => <svg><path d=\"M0 0\" /></svg>;\n";
    for name in ["a.js", "a.mjs", "a.cjs", "a.jsx"] {
        repo.write(name, text);
    }
    let found = repo.found();
    for name in ["a.js", "a.mjs", "a.cjs", "a.jsx"] {
        assert_eq!(found[name], ["1:20"], "{name}");
    }
}

#[test]
fn every_script_of_a_component_is_read() {
    let repo = Repo::new("noDelete", "");
    let script = "delete a.b;\n";
    repo.write(
        "src/Shop.vue",
        &format!("<script>\n{script}</script>\n<script setup lang=\"ts\">\nconst a: Shop = shop;\n{script}</script>\n<template><p>delete a.b;</p></template>\n"),
    );
    repo.write(
        "src/Shop.svelte",
        &format!("<script module>\n{script}</script>\n\n<p>delete a.b;</p>\n"),
    );
    repo.write(
        "src/Shop.astro",
        &format!("---\n{script}---\n<p>delete a.b;</p>\n<script>\n{script}</script>\n"),
    );
    let expected = Places::from([
        ("src/Shop.astro".into(), vec!["2:1".into(), "6:1".into()]),
        ("src/Shop.svelte".into(), vec!["2:1".into()]),
        ("src/Shop.vue".into(), vec!["2:1".into(), "6:1".into()]),
    ]);
    assert_eq!(repo.found(), expected);
    let before = repo.read("src/Shop.vue");
    assert!(repo.lint(&["--fix", "--fix-suggestions"]).status.success());
    assert_eq!(
        repo.read("src/Shop.vue"),
        before.replace(script, "a.b = undefined;\n")
    );
}

#[test]
fn the_name_of_a_component_with_two_scripts_is_reported_once() {
    let repo = Repo::new("useFilenamingConvention", "");
    repo.write(
        "src/my_Shop.vue",
        "<script>\nexport default {};\n</script>\n<script setup>\nopen();\n</script>\n",
    );
    assert_eq!(repo.found()["src/my_Shop.vue"].len(), 1);
}

#[test]
fn a_title_counts_on_the_line_of_its_svg_and_behind_a_comment() {
    let repo = Repo::new("noSvgWithoutTitle", "");
    repo.write(
        "a.jsx",
        "export const signs = [\n  <svg><title>Open</title></svg>,\n  <svg>\n    {/* sign */}\n    <title>Open</title>\n  </svg>,\n  <svg><path /><title>Open</title></svg>,\n];\n",
    );
    assert_eq!(repo.found()["a.jsx"], ["7:3"]);
}

#[test]
fn a_comment_for_biome_still_silences_a_copied_rule() {
    let repo = Repo::new("useWhile", "");
    repo.write(
        "a.ts",
        "let n = 9;\n// biome-ignore lint/complexity/useWhile: it reads better here\nfor (; n > 5; ) n -= 1;\nfor (; n > 0; ) n -= 1;\n",
    );
    assert_eq!(repo.found()["a.ts"], ["4:1"]);
}

#[test]
fn a_glob_of_the_dependencies_ignores_the_folders_above_the_repository() {
    let mut repo = Repo::new(
        "noUndeclaredDependencies",
        ", devDependencies = [\"**/tests/**\", \"scripts/**\"]",
    );
    let above = repo.root.with_file_name("tests");
    std::fs::create_dir_all(&above).unwrap();
    std::fs::rename(&repo.root, above.join("repo")).unwrap();
    repo.root = above.join("repo");
    repo.write(
        "package.json",
        "{ \"name\": \"shop\", \"devDependencies\": { \"till\": \"1\" } }\n",
    );
    for name in ["src/a.js", "scripts/a.js", "tests/a.js"] {
        repo.write(name, "import \"till\";\n");
    }
    let found = repo.found();
    assert_eq!(found.len(), 1);
    assert_eq!(found["src/a.js"], ["1:8"]);
}

#[test]
fn a_copied_rule_is_explained_by_the_pages_of_biome() {
    for (rule, place) in [
        (
            "biome/use-while",
            "https://biomejs.dev/linter/rules/use-while/",
        ),
        (
            "biome/organize-imports",
            "https://biomejs.dev/assist/actions/organize-imports/",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["explain", rule])
            .output()
            .unwrap();
        let out = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
        assert!(out.contains(place), "{out}");
    }
}

#[test]
fn an_array_literal_never_continues_the_line_above() {
    let text = "const a = b\nArray(1, 2).forEach(a)\n";
    let repo = Repo::new("useArrayLiterals", "");
    repo.write("a.js", text);
    assert_eq!(repo.found().len(), 1);
    drop(repo.lint(&["--fix", "--fix-suggestions"]));
    assert_eq!(repo.read("a.js"), text);
}

#[test]
fn a_js_file_of_a_commonjs_package_is_not_in_strict_mode() {
    let strict = "\"use strict\";\nmodule.exports = 1;\n";
    for (rule, expected) in [
        ("noRedundantUseStrict", ["module.js"].as_slice()),
        ("useStrictMode", ["sloppy.js"].as_slice()),
    ] {
        let repo = Repo::new(rule, "");
        repo.write("package.json", "{ \"type\": \"commonjs\" }\n");
        repo.write("strict.js", strict);
        repo.write("sloppy.js", "module.exports = 1;\n");
        repo.write("module.js", "\"use strict\";\nexport const a = 1;\n");
        let found: Vec<String> = repo.found().into_keys().collect();
        assert_eq!(found, expected, "{rule}");
    }
}

#[test]
fn an_else_stays_when_its_code_cannot_stand_alone() {
    for text in [
        "export function f(a) {\n  if (a) {\n    return 1;\n  } else {\n    const x = 2;\n    g(x);\n  }\n  const x = 3;\n  return x;\n}\n",
        "export function f(a, x) {\n  if (a) {\n    return 1;\n  } else {\n    let x = 2;\n    g(x);\n  }\n  return x;\n}\n",
        "export function f(a, b) {\n  if (a) return 1\n  else [b].forEach(g)\n}\n",
        "export function f(a, b) {\n  if (a) { return 1 } else { g() }\n  [b].forEach(g)\n}\n",
        "export function f(a) {\n  if (a) {\n    return 1;\n  } else {\n    g();\n    // last\n  }\n}\n",
    ] {
        let repo = Repo::new("noUselessElse", "");
        repo.write("a.js", text);
        assert_eq!(repo.found().len(), 1, "{text}");
        drop(repo.lint(&["--fix", "--fix-suggestions"]));
        assert_eq!(repo.read("a.js"), text);
    }
}

#[test]
fn a_number_is_not_renamed_where_the_new_name_would_not_be_read() {
    let text = "export const low = (a) => { if (a) return-Infinity; };\nexport const read = (Number) => parseInt(Number);\n";
    let repo = Repo::new("useNumberNamespace", "");
    repo.write("a.js", text);
    assert_eq!(repo.found()["a.js"].len(), 2);
    drop(repo.lint(&["--fix", "--fix-suggestions"]));
    assert_eq!(repo.read("a.js"), text);
}

#[test]
fn a_class_with_decorated_parameters_and_a_script_that_returns_are_read_too() {
    let repo = Repo::new("useWhile", "");
    repo.write(
        "a.ts",
        "for (; open;) sell();\nexport class Shop {\n  constructor(@Inject() private readonly till: Till) {}\n}\n",
    );
    repo.write("a.cjs", "for (; open;) sell();\nif (done) return;\n");
    let found = repo.found();
    assert_eq!(found["a.ts"], ["1:1"]);
    assert_eq!(found["a.cjs"], ["1:1"]);
}

#[test]
fn the_nearest_package_json_names_the_dependencies() {
    let repo = Repo::new("noUndeclaredDependencies", "");
    repo.write("package.json", "{ \"name\": \"shop\" }\n");
    repo.write(
        "till/package.json",
        "{ \"name\": \"till\", \"dependencies\": { \"coin\": \"1\" } }\n",
    );
    for name in ["a.js", "till/a.js"] {
        repo.write(name, "import \"coin\";\n");
    }
    let found: Vec<String> = repo.found().into_keys().collect();
    assert_eq!(found, ["a.js"]);
}

#[test]
fn no_suggestion_puts_code_into_a_comment_or_takes_a_comment_away() {
    for (rule, text) in [
        ("noDelete", "delete shop.sign // gone\n;\n"),
        (
            "useLiteralKeys",
            "export const open = shop // the shop\n[\"open\"];\n",
        ),
        (
            "useArrayLiterals",
            "export const shops = new Array(/* first */ one, two);\n",
        ),
        (
            "useNumberNamespace",
            "export const low = - /* below all */ Infinity;\n",
        ),
    ] {
        let repo = Repo::new(rule, "");
        repo.write("a.js", text);
        let output = repo.lint(&["--fix", "--fix-suggestions"]);
        let after = repo.read("a.js");
        assert!(
            after == text || (rule == "useArrayLiterals" && after.contains("/* first */ one")),
            "{rule}: {after}"
        );
        assert_eq!(
            output.status.code(),
            Some(i32::from(after == text)),
            "{rule}"
        );
    }
}

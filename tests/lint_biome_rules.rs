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
        Self::with_rules(&format!(
            "\"biome/{}\" = {{ level = \"error\"{options} }}\n",
            kebab(rule)
        ))
    }

    fn with_rules(rules: &str) -> Self {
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
            "[lint.javascript]\nplugins = []\n\n[lint.javascript.categories]\ncorrectness = \"off\"\n\n[lint.javascript.rules]\n{rules}"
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

    fn found_by(&self, rule: &str) -> Places {
        let output = self.lint(&["--format", "json", rule]);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        let own = format!("oxlint/biome/{}", kebab(rule));
        let mut places = Places::new();
        for item in report["diagnostics"].as_array().unwrap() {
            if item["rule"] != own.as_str() {
                continue;
            }
            let file = item["path"].as_str().unwrap().replace('\\', "/");
            places
                .entry(file.strip_prefix(&format!("{rule}/")).unwrap().to_owned())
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
    assert_eq!(expected.len(), 90);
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
fn a_copied_rule_finds_the_same_beside_all_others() {
    let expected = std::fs::read_to_string(fixtures().join("expected.json")).unwrap();
    let expected: BTreeMap<String, Places> = serde_json::from_str(&expected).unwrap();
    let rules: Vec<String> = expected
        .keys()
        .map(|rule| format!("\"biome/{}\" = \"error\"", kebab(rule)))
        .collect();
    let repo = Repo::with_rules(&rules.join("\n"));
    for rule in expected.keys() {
        copy(&fixtures().join(rule), &format!("{rule}/"), &repo);
    }
    let mut others = Vec::new();
    for (rule, mut places) in expected {
        for places in places.values_mut() {
            places.sort();
        }
        let found = repo.found_by(&rule);
        if found != places {
            others.push(format!("{rule}: {found:?} and not {places:?}"));
        }
    }
    assert!(others.is_empty(), "{}", others.join("\n"));
}

#[test]
fn a_very_large_file_keeps_every_finding_and_every_suggestion() {
    let repo = Repo::new("useLiteralKeys", "");
    let filler = "x".repeat(4 << 20);
    let code = "shop[\"price\"];\n".repeat(400);
    repo.write("src/shop.ts", &format!("/* {filler} */\n{code}"));
    assert_eq!(repo.found()["src/shop.ts"].len(), 400);
    drop(repo.lint(&["--fix", "--fix-suggestions"]));
    let text = repo.read("src/shop.ts");
    assert_eq!(text.matches("shop.price;").count(), 400);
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
            "export const prices = { 9007199254740991n: 1, 0o10: 2 };\n",
            "{ 9007199254740991: 1, 8: 2 }",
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

const TWO_RULES: &str = "[lint.javascript]\nplugins = []\nhtml = true\n\n[lint.javascript.categories]\ncorrectness = \"off\"\n\n[lint.javascript.rules]\nno-debugger = \"warn\"\n";
const OF_BIOME: &str = "\"biome/use-while\" = \"warn\"\n\"biome/no-double-comparison\" = \"warn\"\n\"biome/organize-imports\" = \"warn\"\n";
const REFUSED: &str = "debugger;\nwith (till) open();\nfor (; till; ) {}\n";

fn said(output: &Output) -> String {
    String::from_utf8([&*output.stdout, &*output.stderr].concat())
        .unwrap()
        .replace('\\', "/")
}

#[test]
fn a_file_that_biome_cannot_read_is_named_once_and_keeps_the_other_findings() {
    let told = "warning: skipped a.js: is not checked by the biome/ rules: Biome cannot read line 2, column 1: `with` statements are not allowed in strict mode\n";
    let repo = Repo::new("useWhile", "");
    repo.write("rasp.toml", &format!("{TWO_RULES}{OF_BIOME}"));
    repo.write("a.js", REFUSED);
    repo.write("b.js", "export const till = 1;\n");
    for args in [&[][..], &["--format", "stylish"], &["--format", "json"]] {
        let output = repo.lint(args);
        let text = said(&output);
        assert_eq!(text.matches(told).count(), 1, "{args:?}: {text}");
        assert!(text.contains("no-debugger"), "{args:?}: {text}");
        assert_eq!(output.status.code(), Some(0), "{args:?}: {text}");
        let strict = repo.lint(&[args, &["--strict"]].concat());
        let text = said(&strict);
        assert_eq!(strict.status.code(), Some(2), "{args:?}: {text}");
        assert!(
            text.contains("strict mode: 1 file was not checked"),
            "{text}"
        );
    }
    let report: Value = serde_json::from_slice(&repo.lint(&["--format", "json"]).stdout).unwrap();
    assert_eq!(report["skipped"].as_array().unwrap().len(), 1, "{report}");
    assert_eq!(report["skipped"][0]["path"], "a.js", "{report}");
    assert_eq!(report["filesChecked"], 2, "{report}");
}

#[test]
fn a_file_that_biome_cannot_read_is_not_named_when_no_rule_of_biome_is_on() {
    let repo = Repo::new("useWhile", "");
    repo.write("rasp.toml", TWO_RULES);
    repo.write("a.js", REFUSED);
    let output = repo.lint(&["--strict"]);
    let text = said(&output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("biome/"), "{text}");
}

#[test]
fn a_script_of_a_page_that_biome_cannot_read_is_named_with_its_line() {
    let repo = Repo::new("useWhile", "");
    repo.write("rasp.toml", &format!("{TWO_RULES}{OF_BIOME}"));
    let page = "<p>\u{e9}</p>\n<script>for (; a; ) {}</script>\n<script>\n  <!-- open();\n  close();\n</script>\n";
    repo.write("a.html", page);
    let text = said(&repo.lint(&[]));
    let told =
        "skipped a.html: is not checked by the biome/ rules: Biome cannot read line 4, column 3: ";
    assert_eq!(text.matches(told).count(), 1, "{text}");
    assert!(text.contains("use-while"), "{text}");
}

#[test]
fn a_number_as_a_key_keeps_its_name_and_zero_is_not_octal() {
    let before = "module.exports = {\n  0: 1,\n  0n: 1,\n  0e1: 1,\n  0E5: 1,\n  0.5: 1,\n  0.5_1: 1,\n  08: 1,\n  00: 1,\n  017: 1,\n  1_0: 1,\n  1e2_1: 1,\n  0XfF: 1,\n  0b11n: 1,\n  0O17: 1,\n  12n: 1,\n  0x20000000000001n: 1,\n  9007199254740993n: 1,\n};\n";
    let after = "module.exports = {\n  0: 1,\n  0: 1,\n  0e1: 1,\n  0E5: 1,\n  0.5: 1,\n  0.51: 1,\n  08: 1,\n  0: 1,\n  15: 1,\n  10: 1,\n  1e21: 1,\n  255: 1,\n  3: 1,\n  15: 1,\n  12: 1,\n  0x20000000000001n: 1,\n  9007199254740993n: 1,\n};\n";
    let repo = Repo::new("useSimpleNumberKeys", "");
    repo.write("a.cjs", before);
    let report: Value = serde_json::from_slice(&repo.lint(&["--format", "json"]).stdout).unwrap();
    let found: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let message = item["message"].as_str().unwrap();
            let what = message.split(' ').next().unwrap();
            format!("{} {what}", item["line"])
        })
        .collect();
    let expected = [
        "3 Bigint",
        "7 Number",
        "9 Octal",
        "10 Octal",
        "11 Number",
        "12 Number",
        "13 Hexadecimal",
        "14 Binary",
        "15 Octal",
        "16 Bigint",
        "17 Hexadecimal",
        "18 Bigint",
    ];
    assert_eq!(found, expected, "{report}");
    drop(repo.lint(&["--fix", "--fix-suggestions"]));
    assert_eq!(repo.read("a.cjs"), after);
}

#[test]
fn a_class_is_named_instead_of_this_only_where_both_are_the_same() {
    let class = |body: &str| format!("export class Till extends Shop {{\n  {body}\n}}\n");
    let repo = Repo::new("noThisInStatic", "");
    let lint = |name: &str, body: &str| {
        repo.write(name, &class(body));
        let report: Value =
            serde_json::from_slice(&repo.lint(&["--format", "json"]).stdout).unwrap();
        let found = report["diagnostics"].as_array().unwrap().len();
        drop(repo.lint(&["--fix", "--fix-suggestions"]));
        let after = repo.read(name);
        std::fs::remove_file(repo.root.join(name)).unwrap();
        (found, after)
    };
    for (name, body) in [
        ("a.js", "static open(Till) { return this.desk; }"),
        (
            "a.js",
            "static open() { const Till = 1; return this.desk + Till; }",
        ),
        (
            "a.js",
            "static open() { const { desk: Till } = b; return this.desk + Till; }",
        ),
        (
            "a.js",
            "static open() { { class Till {} } return this.desk; }",
        ),
        ("a.js", "static open(Shop) { return super.desk; }"),
        ("a.js", "static open() { return super.open(); }"),
        ("a.js", "static open() { super.desk = 1; }"),
    ] {
        assert_eq!(lint(name, body), (1, class(body)));
    }
    for (name, body) in [
        ("a.js", "static [this.desk]() {}"),
        ("a.js", "@on(this.desk) static open() {}"),
        (
            "a.js",
            "static open() { return class Desk { size = this.width; }; }",
        ),
        ("a.ts", "static open(@on(this.desk) desk) {}"),
        ("a.ts", "static open(this: Door) { return this.desk; }"),
    ] {
        assert_eq!(lint(name, body), (0, class(body)));
    }
    for (body, after) in [
        (
            "static open() { return () => this.desk; }",
            "static open() { return () => Till.desk; }",
        ),
        ("static { this.desk = 1; }", "static { Till.desk = 1; }"),
        (
            "static open() { return class Desk extends this.Base {}; }",
            "static open() { return class Desk extends Till.Base {}; }",
        ),
        (
            "static open() { return class Desk { [this.key]() {} }; }",
            "static open() { return class Desk { [Till.key]() {} }; }",
        ),
        (
            "static open() { return super.desk; }",
            "static open() { return Shop.desk; }",
        ),
    ] {
        assert_eq!(lint("a.js", body), (1, class(after)));
    }
}

#[test]
fn a_choice_that_the_parser_of_biome_reads_again_and_again_is_named() {
    let nested = |levels: usize| {
        format!(
            "for (; open;) sell();\nx = {}1;\n",
            "a ? (b) : c => ".repeat(levels)
        )
    };
    let repo = Repo::new("useWhile", "");
    repo.write("a.js", &nested(12));
    repo.write("b.js", &nested(22));
    repo.write("c.js", &"x = a ? (b) : c => 1;\n".repeat(4_000));
    let report: Value = serde_json::from_slice(&repo.lint(&["--format", "json"]).stdout).unwrap();
    let skipped = report["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{report}");
    assert_eq!(skipped[0]["path"], "b.js");
    assert_eq!(
        skipped[0]["reason"],
        "is not checked by the biome/ rules: Biome cannot read line 2, column 5: `a ? (b) : c => d` is nested too deeply to be read in time"
    );
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{report}");
    assert_eq!(found[0]["path"], "a.js", "{report}");
}

#[test]
fn components_and_scripts_without_an_extension_are_read_by_the_rules_of_biome() {
    let repo = Repo::new("useWhile", "");
    let loop_in = "for (; x; ) {}\n";
    let wanted = "while (x) {}\n";
    for (file, before, after, line) in [
        (
            "a.vue",
            "<template>\n  <p>a</p>\n</template>\n<script>\n",
            "</script>\n",
            5,
        ),
        (
            "b.vue",
            "<script setup lang=\"ts\">\nlet x: number;\n",
            "</script>\n",
            3,
        ),
        (
            "c.vue",
            "<script lang=\"tsx\">\nlet x = <b />;\n",
            "</script>\n",
            3,
        ),
        (
            "d.svelte",
            "<p>a</p>\n<script lang=\"ts\">\nlet x: number;\n",
            "</script>\n",
            4,
        ),
        ("e.svelte", "<script>\n$: y = 1;\n", "</script>\n", 3),
        (
            "f.astro",
            "---\nlet x: number;\nif (y) return y;\n",
            "---\n<p>a</p>\n",
            4,
        ),
        (
            "g.astro",
            "---\n---\n<script>\nlet x: number;\n",
            "</script>\n",
            5,
        ),
        ("H.VUE", "<script>\n", "</script>\n", 2),
        ("I.JS", "let x;\n", "", 2),
        ("bin/tool", "#!/usr/bin/env node\nif (y) return;\n", "", 3),
    ] {
        repo.write(file, &format!("{before}{loop_in}{after}"));
        let report: Value =
            serde_json::from_slice(&repo.lint(&["--format", "json", file]).stdout).unwrap();
        let found: Vec<_> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|one| one.to_string().contains("use-while"))
            .map(|one| one["line"].as_u64().unwrap())
            .collect();
        assert_eq!(found, [line], "{file}: {report}");
        drop(repo.lint(&["--fix", file]));
        assert_eq!(repo.read(file), format!("{before}{wanted}{after}"));
    }
}

#[test]
fn the_name_of_a_component_is_told_once_and_not_for_each_of_its_scripts() {
    let repo = Repo::new("useFilenamingConvention", "");
    let scripts = "<script>\na;\n</script>\n<script setup>\nb;\n</script>\n";
    repo.write("A_bC.vue", scripts);
    repo.write("a-bc.vue", scripts);
    let found = repo.found();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found["A_bC.vue"].len(), 1, "{found:?}");
}

#[test]
fn a_component_that_biome_cannot_read_is_named() {
    let repo = Repo::new("useWhile", "");
    let nested = "a ? (b) : c => ".repeat(23);
    repo.write(
        "a.vue",
        &format!("<script>\nb();\nx = {nested}1;\n</script>\n"),
    );
    let output = repo.lint(&["--strict"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(
        said.contains(
            "skipped a.vue: is not checked by the biome/ rules: Biome cannot read line 3"
        ),
        "{said}"
    );
}

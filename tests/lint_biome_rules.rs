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

fn places(rule: &str, files: &[(&str, &str)]) -> Places {
    let repo = Repo::new(rule, "");
    for (name, text) in files {
        repo.write(name, text);
    }
    repo.found()
}

fn repaired(rule: &str, name: &str, text: &str) -> String {
    let repo = Repo::new(rule, "");
    repo.write(name, text);
    drop(repo.lint(&["--fix", "--fix-suggestions"]));
    repo.read(name)
}

const OTHER_THAN_BIOME: [(&str, &str, &str, bool); 3] = [
    ("noRedundantUseStrict", "commonJsValid.js", "2:1", false),
    ("noStringCaseMismatch", "invalid.js", "4:1", true),
    ("noStringCaseMismatch", "invalid.js", "7:1", true),
];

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
        for (_, file, place, is_found) in OTHER_THAN_BIOME.iter().filter(|other| other.0 == rule) {
            let known = places.entry((*file).to_owned()).or_default();
            if *is_found {
                known.push((*place).to_owned());
                known.sort();
            } else {
                known.retain(|known| known != place);
            }
        }
        places.retain(|_, places| !places.is_empty());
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
            "export const text = `\\0${\"a\"}`;\n",
            "export const text = \"\\0a\";\n",
        ),
        (
            "noUselessContinue",
            "a.js",
            "for (const shop of shops) {\n  try {\n    open(shop);\n  } catch {\n    continue;\n  }\n}\n",
            "catch {\n  }\n}\n",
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
            "let total = 1;\n",
            "\"use strict\";\nlet total = 1;\n",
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
            "export const args = process.argv;\n",
            "import process from \"node:process\";",
        ),
        (
            "useArrowFunction",
            "a.js",
            "export const shop = function () {};\n",
            "export const shop = () => {};\n",
        ),
        (
            "useExportType",
            "a.ts",
            "export { type Shop } from \"./shop\";\n",
            "export type { Shop } from \"./shop\";\n",
        ),
        (
            "useNodeAssertStrict",
            "a.ts",
            "import assert from \"node:assert\";\nassert.strictEqual(1, 1);\n",
            "import assert from \"node:assert/strict\";\nassert.strictEqual(1, 1);\n",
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
    ] {
        let repo = Repo::new(rule, "");
        repo.write(file, before);
        drop(repo.lint(&["--fix"]));
        assert_eq!(repo.read(file), after, "{rule}");
    }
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
    let repo = Repo::new("noSecrets", ", entropyThreshold = 110");
    repo.write("a.ts", &text);
    assert_eq!(repo.found()["a.ts"], ["1:20"]);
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
fn a_global_is_reported_when_the_config_denies_it() {
    let repo = Repo::new(
        "noRestrictedGlobals",
        ", deniedGlobals = { \"$\" = \"Import it.\" }",
    );
    copy(&fixtures().join("noRestrictedGlobals"), "", &repo);
    assert_eq!(repo.found()["additionalGlobal.js"], ["1:13"]);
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
fn a_comment_for_biome_still_silences_a_copied_rule() {
    let repo = Repo::new("useWhile", "");
    repo.write(
        "a.ts",
        "let n = 9;\n// biome-ignore lint/complexity/useWhile: it reads better here\nfor (; n > 5; ) n -= 1;\nfor (; n > 0; ) n -= 1;\n",
    );
    assert_eq!(repo.found()["a.ts"], ["4:1"]);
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
fn a_repair_that_loses_a_comment_or_breaks_the_syntax_is_left_to_you() {
    for (rule, name, text) in [
        (
            "useWhile",
            "a.js",
            "let n = 9;\nfor (; n > 0 // tills left\n; ) n -= 1;\n",
        ),
        (
            "useOptionalChain",
            "a.js",
            "export const open = shop && /* the till */ shop.till;\n",
        ),
        (
            "useOptionalChain",
            "a.js",
            "export const open = new (shop || {}).Till();\n",
        ),
        (
            "useArrowFunction",
            "a.js",
            "export const open = function /* a till */ () {\n  return 1;\n};\n",
        ),
        (
            "noRedundantUseStrict",
            "a.mjs",
            "// a shop\n\"use strict\"; // always\nexport const shop = 1;\n",
        ),
    ] {
        assert_eq!(places(rule, &[(name, text)]).len(), 1, "{rule}\n{text}");
        let after = repaired(rule, name, text);
        for comment in [
            "// tills left\n",
            "/* the till */",
            "/* a till */",
            "// always",
        ] {
            assert_eq!(after.contains(comment), text.contains(comment), "{after}");
        }
        assert!(!after.contains("?.Till("), "{after}");
    }
}

#[test]
fn a_file_with_a_parameter_decorator_or_a_slip_is_linted_like_any_other() {
    let found = places(
        "noForIn",
        &[
            (
                "till.ts",
                "class Till {\n  constructor(@Inject(SHOP) private shop: Shop) {}\n}\nfor (const key in Till) open(key);\n",
            ),
            (
                "scripts.js",
                "var open = function (package) { return package; };\nfor (const key in open) open(key);\n",
            ),
        ],
    );
    assert_eq!(found["till.ts"], ["4:1"]);
    assert_eq!(found["scripts.js"], ["2:1"]);
}

#[test]
fn a_js_file_of_node_without_an_import_is_a_script() {
    let strict = "\"use strict\";\nexports.here = require(\"path\").join(__dirname, \"a\");\n";
    let loose = "exports.here = __dirname;\n";
    let module = [("package.json", "{ \"type\": \"module\" }\n")];
    for (rule, text, as_script, as_module) in [
        ("noRedundantUseStrict", strict, None, Some("1:1")),
        ("noGlobalDirnameFilename", strict, None, Some("2:37")),
        ("useStrictMode", strict, None, None),
        ("useStrictMode", loose, Some("1:1"), None),
        (
            "useStrictMode",
            "open(new URL(import.meta.url), exports);\n",
            None,
            None,
        ),
    ] {
        let files = [("a.js", text)];
        let found = |files: &[(&str, &str)]| {
            let found = places(rule, files).remove("a.js");
            found.map(|places| places.join(" "))
        };
        assert_eq!(found(&files).as_deref(), as_script, "{rule}");
        assert_eq!(
            found(&[files, module].concat()).as_deref(),
            as_module,
            "{rule}"
        );
    }
}

#[test]
fn a_flat_map_that_is_no_identity_is_not_one() {
    for text in [
        "shops.flatMap(async (shop) => shop);\n",
        "shops.flatMap(function* (shop) { return shop; });\n",
        "Effect.flatMap((shop) => shop);\n",
        "shops.values().flatMap((shop) => shop);\n",
        "stream.flatMap((shop) => shop, { signal });\n",
    ] {
        assert_eq!(
            places("noFlatMapIdentity", &[("a.js", text)]),
            Places::new()
        );
    }
    assert_eq!(
        repaired(
            "noFlatMapIdentity",
            "a.ts",
            "shops.flatMap<Shop>((shop) => shop);\n"
        ),
        "shops.flat();\n"
    );
}

#[test]
fn a_case_mismatch_is_only_in_text_and_its_repair_keeps_the_quotes() {
    let text =
        "if (name.toLowerCase() === null) open();\nif (name.toUpperCase() === \"A\\nB\") open();\n";
    assert_eq!(
        places("noStringCaseMismatch", &[("a.js", text)]),
        Places::new()
    );
    assert_eq!(
        repaired(
            "noStringCaseMismatch",
            "a.js",
            "if (name.toLowerCase() === 'The \"Till\"') open();\n"
        ),
        "if (name.toLowerCase() === 'the \"till\"') open();\n"
    );
}

#[test]
fn a_continue_in_a_finally_block_is_not_useless() {
    let text = "for (const shop of shops) {\n  try {\n    return open(shop);\n  } finally {\n    continue;\n  }\n}\n";
    assert_eq!(
        places("noUselessContinue", &[("a.cjs", text)]),
        Places::new()
    );
}

#[test]
fn a_response_is_rewritten_only_when_the_static_method_does_the_same() {
    for text in [
        "export const a = new Response(null, { status: 302, headers: { Location: \"/till\" } });\n",
        "export const b = new Response(JSON.stringify(...shops), { headers: { \"content-type\": \"application/json\" } });\n",
    ] {
        assert_eq!(repaired("useStaticResponseMethods", "a.js", text), text);
    }
}

#[test]
fn an_export_in_a_namespace_or_of_an_unknown_name_is_no_type_export() {
    let text =
        "declare module \"till\" {\n  interface Till {}\n  export { Till };\n}\nexport { Shop };\n";
    assert_eq!(places("useExportType", &[("a.d.ts", text)]), Places::new());
}

#[test]
fn a_function_that_makes_objects_stays_a_function() {
    let text = "const Shop = function () {};\nexport const shop = new Shop();\nconst Till = function () {};\nTill.prototype.open = 1;\nlib.Desk = function () {};\nlib.Desk.prototype.open = 1;\nclass Small extends lib.Lamp {}\nlib.Lamp = function () {};\nexport { Small };\n";
    assert_eq!(places("useArrowFunction", &[("a.js", text)]), Places::new());
}

#[test]
fn an_arrow_function_keeps_every_statement() {
    assert_eq!(
        repaired(
            "useArrowFunction",
            "a.js",
            "export const open = function () {\n  return till();\n  function till() {}\n};\n"
        ),
        "export const open = () => {\n  return till();\n  function till() {}\n};\n"
    );
    let twice = "exports.add = function (a, a) { return a; };\n";
    assert_eq!(repaired("useArrowFunction", "a.cjs", twice), twice);
}

#[test]
fn an_optional_chain_keeps_the_check_before_it() {
    assert_eq!(
        repaired(
            "useOptionalChain",
            "a.js",
            "if (count !== undefined && shop && shop.till) open();\n"
        ),
        "if (count !== undefined && shop?.till) open();\n"
    );
}

#[test]
fn an_optional_chain_is_not_asked_for_where_a_value_is_set() {
    let text = "(shop || {}).till.open = 1;\n(shop || {}).till;\n";
    assert_eq!(
        places("useOptionalChain", &[("a.js", text)])["a.js"],
        ["2:1"]
    );
}

#[test]
fn the_import_of_process_is_written_once_and_only_into_a_module() {
    assert_eq!(
        repaired(
            "noProcessGlobal",
            "a.js",
            "import a from \"./a.js\";\nexport const first = process.argv;\nimport b from \"./b.js\";\nexport const second = [process.pid, a, b];\n"
        ),
        "import a from \"./a.js\";\nexport const first = process.argv;\nimport b from \"./b.js\";\nimport process from \"node:process\";\nexport const second = [process.pid, a, b];\n"
    );
    for text in [
        "exports.args = process.argv;\n",
        "export const args = globalThis.process.argv;\n",
        "export const args = typeof process === \"undefined\" ? [] : process.argv;\n",
    ] {
        assert_eq!(repaired("noProcessGlobal", "a.js", text), text);
    }
    assert_eq!(
        repaired(
            "noProcessGlobal",
            "a.ts",
            "import a from \"./a.js\";\nexport namespace Till {\n  export const args = [process.argv, a];\n}\n"
        ),
        "import a from \"./a.js\";\nimport process from \"node:process\";\nexport namespace Till {\n  export const args = [process.argv, a];\n}\n"
    );
}

#[test]
fn a_static_member_keeps_its_receiver_and_its_class() {
    for text in [
        "export class Till extends Shop {\n  static open() {\n    return super.open();\n  }\n}\n",
        "export class Till {\n  static open(Till) {\n    return this.desk;\n  }\n}\n",
    ] {
        assert_eq!(places("noThisInStatic", &[("a.js", text)]).len(), 1);
        assert_eq!(repaired("noThisInStatic", "a.js", text), text);
    }
    let text =
        "export function make() {\n  return class Till {\n    static [this.name]() {}\n  };\n}\n";
    assert_eq!(places("noThisInStatic", &[("a.js", text)]), Places::new());
    assert_eq!(
        repaired(
            "noThisInStatic",
            "a.js",
            "export class Till {\n  static make() {\n    return class Desk extends this.Base {};\n  }\n}\n"
        ),
        "export class Till {\n  static make() {\n    return class Desk extends Till.Base {};\n  }\n}\n"
    );
}

#[test]
fn a_joined_template_makes_no_new_escape() {
    let text = "export const text = `\\0${\"1\"}`;\n";
    assert_eq!(
        repaired("noUnnecessaryTemplateExpression", "a.js", text),
        text
    );
}

#[test]
fn a_number_key_keeps_its_name() {
    let text = "export const prices = { 9007199254740993n: 1, 0n: 2, 0e1_0: 3, 0e5: 4 };\n";
    assert_eq!(
        places("useSimpleNumberKeys", &[("a.js", text)])["a.js"],
        ["1:25", "1:47", "1:54"]
    );
    assert_eq!(
        repaired("useSimpleNumberKeys", "a.js", text),
        "export const prices = { 9007199254740993n: 1, 0: 2, 0e10: 3, 0e5: 4 };\n"
    );
    let repo = Repo::new("useSimpleNumberKeys", "");
    repo.write("a.js", "export const prices = { 0n: 2, 0b1: 3 };\n");
    let said = String::from_utf8(repo.lint(&[]).stdout).unwrap();
    assert!(said.contains("Bigint is not allowed here:"), "{said}");
    assert!(
        said.contains("Binary number literal is not allowed here:"),
        "{said}"
    );
}

#[test]
fn a_server_function_that_returns_no_promise_is_not_made_async() {
    let text = "\"use server\";\nexport function open(): number {\n  return 1;\n}\n";
    assert_eq!(
        places("useReactAsyncServerFunction", &[("a.ts", text)]).len(),
        1
    );
    assert_eq!(repaired("useReactAsyncServerFunction", "a.ts", text), text);
}

#[test]
fn an_asterisk_that_belongs_to_the_text_of_a_comment_stays() {
    let text = "/**\n '*' opens a till\n a * b\n * * first\n * * second **\n * *\\/\n * **bold** */\nexport const shop = 1;\n/** *shop* */\nexport const till = 1;\n";
    assert_eq!(
        places("useSingleJsDocAsterisk", &[("a.js", text)]),
        Places::new()
    );
    assert_eq!(
        repaired(
            "useSingleJsDocAsterisk",
            "a.js",
            "class Shop {\n    /**\n     ** Opens *the* till.\n     **/\n    open() {}\n}\n"
        ),
        "class Shop {\n    /**\n     * Opens *the* till.\n     */\n    open() {}\n}\n"
    );
}

#[test]
fn a_column_counts_characters() {
    let text = "const a = \"\u{e9}\u{1f600}\"; for (const key in a) open(key);\n";
    assert_eq!(places("noForIn", &[("a.js", text)])["a.js"], ["1:17"]);
}

#[test]
fn a_title_of_an_svg_is_found_on_any_line() {
    let text = "export const sign = (name) => [\n  <svg><title>Shop</title><path /></svg>,\n  <svg>{name && <title>{name}</title>}</svg>,\n  <svg>{/* a till */}<title>Till</title></svg>,\n  <svg><title></title><path /></svg>,\n];\n";
    assert_eq!(
        places("noSvgWithoutTitle", &[("a.jsx", text)])["a.jsx"],
        ["5:3"]
    );
}

#[test]
fn a_redirect_is_rewritten_to_a_redirect() {
    assert_eq!(
        repaired(
            "useStaticResponseMethods",
            "a.js",
            "export const moved = new Response(null, { status: 302, headers: { Location: \"https://example.com/till\" } });\n"
        ),
        "export const moved = Response.redirect(\"https://example.com/till\", 302);\n"
    );
}

#[test]
fn an_else_with_a_name_of_its_own_stays() {
    let text = "function open(a) {\n  if (a) {\n    return 1;\n  } else {\n    const till = 2;\n    use(till);\n  }\n  const till = 3;\n  return till;\n}\n";
    assert_eq!(places("noUselessElse", &[("a.js", text)]).len(), 1);
    assert_eq!(repaired("noUselessElse", "a.js", text), text);
}

#[test]
fn some_is_only_asked_of_an_array_and_written_where_it_says_the_same() {
    for text in [
        "if ($(\"li\").filter(open).length > 0) go();\n",
        "if (rows.filter(\":visible\").length > 0) go();\n",
    ] {
        assert_eq!(places("useArraySome", &[("a.js", text)]), Places::new());
    }
    let text = "if (rows?.findIndex(open) !== -1) go();\n";
    assert_eq!(places("useArraySome", &[("a.js", text)]).len(), 1);
    assert_eq!(repaired("useArraySome", "a.js", text), text);
}

#[test]
fn a_computed_name_that_says_constructor_is_no_constructor() {
    let text = "export class Till {\n  [\"constructor\"]() {}\n}\n";
    assert_eq!(places("useLiteralKeys", &[("a.js", text)]), Places::new());
}

#[test]
fn a_delete_whose_value_is_used_is_left_to_you() {
    let text = "if (delete shop.till) open();\n";
    assert_eq!(places("noDelete", &[("a.js", text)]).len(), 1);
    assert_eq!(repaired("noDelete", "a.js", text), text);
    assert_eq!(
        repaired("noDelete", "a.js", "delete shop.till;\n"),
        "shop.till = undefined;\n"
    );
}

#[test]
fn two_comparisons_of_objects_do_not_become_an_equality() {
    for text in ["open(a < b || a > b);\n", "open(a <= b && a >= b);\n"] {
        assert_eq!(places("noDoubleComparison", &[("a.js", text)]).len(), 1);
        assert_eq!(repaired("noDoubleComparison", "a.js", text), text);
    }
}

#[test]
fn a_finding_says_in_words_what_its_repair_does() {
    for (rule, text, said) in [
        (
            "useArrowFunction",
            "export const open = function () {\n  return 1;\n};\n",
            "This function expression can be turned into an arrow function: Use an arrow function instead",
        ),
        (
            "noGlobalDirnameFilename",
            "export const here = __dirname;\n",
            "Don't use __dirname: Replace __dirname with import.meta.dirname",
        ),
    ] {
        let repo = Repo::new(rule, "");
        repo.write("a.js", text);
        let out = String::from_utf8(repo.lint(&[]).stdout).unwrap();
        assert!(out.contains(said), "{out}");
    }
}

#[test]
fn a_function_called_fit_that_runs_no_test_is_no_focused_test() {
    for text in [
        "fit();\n",
        "const size = fit(sizeAt(3));\n",
        "fit(\"Till\", \"Shop\");\n",
    ] {
        assert_eq!(places("noFocusedTests", &[("a.js", text)]), Places::new());
    }
    for text in ["fit(\"opens\", () => {});\n", "fit(\"opens\", opens);\n"] {
        assert_eq!(places("noFocusedTests", &[("a.js", text)]).len(), 1);
    }
}

#[test]
fn a_script_that_strict_mode_breaks_is_not_made_strict() {
    for text in [
        "if (typeof Till === \"undefined\") Till = require(\"./till\");\n",
        "const open = function () { return arguments.callee; };\nopen();\n",
        "const all = (function () { return this; })();\nall.till = 1;\n",
    ] {
        assert_eq!(places("useStrictMode", &[("a.cjs", text)]).len(), 1);
        assert_eq!(repaired("useStrictMode", "a.cjs", text), text);
    }
    let text = "let till;\ntill = 1;\nexports = module.exports = till;\n";
    assert_eq!(
        repaired("useStrictMode", "a.cjs", text),
        format!("\"use strict\";\n{text}")
    );
}

#[test]
fn a_script_in_typescript_stays_a_script() {
    let text = "\"use strict\";\nimport type { Till } from \"./till.ts\";\nconst path: typeof import(\"path\") = require(\"path\");\nexport type Shop = Till;\npath.join(__dirname, process.argv[2]);\n";
    for rule in ["noRedundantUseStrict", "noGlobalDirnameFilename"] {
        assert_eq!(places(rule, &[("a.ts", text)]), Places::new());
    }
    assert_eq!(places("noProcessGlobal", &[("a.ts", text)]).len(), 1);
    assert_eq!(repaired("noProcessGlobal", "a.ts", text), text);
}

#[test]
fn import_meta_is_written_only_where_it_exists() {
    let text = "import path from \"node:path\";\nexport const here = path.join(__dirname);\n";
    for (manifest, is_repaired) in [("{}\n", false), ("{ \"type\": \"module\" }\n", true)] {
        let repo = Repo::new("noGlobalDirnameFilename", "");
        repo.write("package.json", manifest);
        repo.write("a.ts", text);
        assert_eq!(repo.found().len(), 1);
        drop(repo.lint(&["--fix", "--fix-suggestions"]));
        assert_eq!(
            repo.read("a.ts").contains("import.meta.dirname"),
            is_repaired
        );
    }
}

#[test]
fn an_optional_chain_is_written_only_where_null_and_undefined_mean_the_same() {
    for text in [
        "export const name = shop && shop.name;\n",
        "export const name = (shop) => shop && shop.name;\n",
        "export const names = shops.map((shop) => shop && shop.name);\n",
        "export const name = (shop && shop.name) ?? 1;\n",
        "open(shop && shop.name);\n",
    ] {
        assert_eq!(places("useOptionalChain", &[("a.js", text)]).len(), 1);
        assert_eq!(repaired("useOptionalChain", "a.js", text), text);
    }
    for (before, after) in [
        (
            "if (shop && shop.name) open();\n",
            "if (shop?.name) open();\n",
        ),
        ("shop && shop.open();\n", "shop?.open();\n"),
        (
            "export const name = (shop && shop.name) || 1;\n",
            "export const name = (shop?.name) || 1;\n",
        ),
        (
            "export const open = shops.filter((shop) => shop && shop.isOpen);\n",
            "export const open = shops.filter((shop) => shop?.isOpen);\n",
        ),
        (
            "export const closed = !shop || !shop.till || shop.till.count !== 1;\n",
            "export const closed = shop?.till?.count !== 1;\n",
        ),
        (
            "export const closed = !shop || !shop.isOpen;\n",
            "export const closed = !shop?.isOpen;\n",
        ),
    ] {
        assert_eq!(repaired("useOptionalChain", "a.js", before), after);
    }
}

#[test]
fn a_loose_comparison_is_not_made_strict() {
    let text = "import assert from \"node:assert\";\nassert.deepEqual([1], [\"1\"]);\n";
    assert_eq!(places("useNodeAssertStrict", &[("a.js", text)]).len(), 1);
    assert_eq!(repaired("useNodeAssertStrict", "a.js", text), text);
    assert_eq!(
        repaired(
            "useNodeAssertStrict",
            "a.js",
            "import assert from \"node:assert\";\nassert.ok(1);\n"
        ),
        "import assert from \"node:assert/strict\";\nassert.ok(1);\n"
    );
}

#[test]
fn an_array_that_may_get_only_a_length_keeps_its_constructor() {
    let text = "export const rows = new Array(...sizes);\n";
    assert_eq!(places("useArrayLiterals", &[("a.js", text)]).len(), 1);
    assert_eq!(repaired("useArrayLiterals", "a.js", text), text);
}

#[test]
fn a_semicolon_after_text_in_braces_belongs_to_the_text() {
    let text = "export const shown = (\n  <code>\n    {\"}\"};\n  </code>\n);\nexport const shop = (\n  <div>\n    {open()};\n    <b />\n  </div>\n);\n";
    assert_eq!(
        places("noSuspiciousSemicolonInJsx", &[("a.jsx", text)]),
        Places::from([("a.jsx".to_owned(), vec!["8:13".to_owned()])])
    );
}

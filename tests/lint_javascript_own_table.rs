use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(status.success());
        let repo = Self { _dir: dir, root };
        for (path, text) in files {
            repo.write(path, text);
        }
        repo
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn exists(&self, path: &str) -> bool {
        self.root.join(path).exists()
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        let out = [output.stdout, output.stderr].concat();
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8(out).unwrap(),
        )
    }
}

const VAR: &str = "var total = 1;\nexport default total;\n";

fn check(config: &str, file: &str, text: &str, found: &[&str], silent: &[&str]) {
    let repo = Repo::new(&[("rasp.toml", config), (file, text)]);
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(
        code,
        i32::from(!found.is_empty()),
        "{config}\nended with {code}:\n{out}"
    );
    for rule in found {
        assert!(out.contains(rule), "{rule} is missing:\n{config}\n{out}");
    }
    for rule in silent {
        assert!(!out.contains(rule), "{rule} is there:\n{config}\n{out}");
    }
}

#[test]
fn a_rule_takes_a_level_or_a_table_with_its_options() {
    check("", "a.js", VAR, &[], &["no-var"]);
    let level = "[lint.javascript.rules]\nno-var = \"error\"\n";
    check(level, "a.js", VAR, &["no-var"], &[]);
    let used = "export const same = (a, b) => a == b || a == null;\n";
    let always = "[lint.javascript.rules]\neqeqeq = \"error\"\n";
    check(always, "a.js", used, &["eqeqeq", "2 errors"], &[]);
    let positional = "[lint.javascript.rules]\neqeqeq = { level = \"error\", options = [\"always\", { null = \"ignore\" }] }\n";
    check(
        positional,
        "a.js",
        used,
        &["eqeqeq", "1 error"],
        &["2 errors"],
    );
    let long = "export const add = (a, b, c) => a + b + c;\n";
    let many = "[lint.javascript.rules]\nmax-params = { level = \"error\", max = 2 }\n";
    check(many, "a.js", long, &["max-params"], &[]);
    let enough = "[lint.javascript.rules]\nmax-params = { level = \"error\", max = 3 }\n";
    check(enough, "a.js", long, &[], &["max-params"]);
}

#[test]
fn categories_plugins_globals_and_environments_are_read() {
    let off = "[lint.javascript.categories]\ncorrectness = \"off\"\n";
    check(off, "a.js", "debugger;\n", &[], &["no-debugger"]);
    let image = "export const Logo = () => <img src=\"/logo.png\" />;\n";
    let plugin = "[lint.javascript]\nplugins = [\"jsx-a11y\"]\n\n[lint.javascript.rules]\n\"jsx-a11y/alt-text\" = \"error\"\n";
    check(plugin, "a.jsx", image, &["alt-text"], &[]);
    let page = "export const title = () => document.title + shop.name;\n";
    let undefined = "[lint.javascript.rules]\nno-undef = \"error\"\n";
    check(undefined, "a.js", page, &["document", "shop"], &[]);
    let known = "[lint.javascript]\nenv = { browser = true }\nglobals = { shop = \"readonly\" }\n\n[lint.javascript.rules]\nno-undef = \"error\"\n";
    check(known, "a.js", page, &[], &["no-undef"]);
}

#[test]
fn overrides_and_excluded_files_follow_their_globs() {
    let config = "[lint.javascript]\nexclude = [\"vendor/\"]\n\n[lint.javascript.rules]\nno-var = \"error\"\n\n[[lint.javascript.overrides]]\nfiles = [\"**/*.test.js\"]\nexclude_files = [\"strict/**\"]\nrules = { no-var = \"off\" }\n";
    let repo = Repo::new(&[
        ("rasp.toml", config),
        ("app.js", VAR),
        ("app.test.js", VAR),
        ("strict/pay.test.js", VAR),
        ("vendor/lib.js", VAR),
    ]);
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 1, "{out}");
    for file in ["app.js", "pay.test.js"] {
        assert!(out.contains(file), "{file}:\n{out}");
    }
    for file in ["app.test.js", "lib.js"] {
        assert!(!out.contains(file), "{file}:\n{out}");
    }
}

#[test]
fn a_rule_can_be_off_for_one_file_alone() {
    let config = "[lint.javascript]\nplugins = [\"unicorn\"]\n\n[[lint.javascript.overrides]]\nfiles = [\"**/*\"]\nrules = { \"unicorn/prefer-dom-node-text-content\" = \"error\" }\n\n[[lint.javascript.overrides]]\nfiles = [\"shop/src/measure.ts\"]\nrules = { \"unicorn/prefer-dom-node-text-content\" = \"off\" }\n";
    let text = "export const seen = document.body.innerText.length;\n";
    let repo = Repo::new(&[
        ("rasp.toml", config),
        ("shop/src/measure.ts", text),
        ("shop/src/other.ts", text),
        ("src/measure.ts", text),
    ]);
    for below in ["", "shop/src"] {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--format", "json"])
            .current_dir(repo.root.join(below))
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        let mut files: Vec<String> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["path"].as_str().unwrap().replace('\\', "/"))
            .collect();
        files.sort();
        let wanted: &[&str] = if below.is_empty() {
            &["shop/src/other.ts", "src/measure.ts"]
        } else {
            &["shop/src/other.ts"]
        };
        assert_eq!(files, wanted, "{below}");
    }
}

#[test]
fn a_mistake_in_the_table_is_an_error_that_names_the_right_word() {
    for (config, said) in [
        (
            "[lint.javascript.rules]\nno-debuggr = \"error\"\n",
            &["unknown rule `no-debuggr`", "no-debugger"][..],
        ),
        (
            "[lint.javascript]\nplugin = [\"react\"]\n",
            &["plugin", "plugins"],
        ),
        (
            "[lint.javascript.rules]\neqeqeq = { options = [\"always\"] }\n",
            &["rule `eqeqeq`", "needs a `level`"],
        ),
        (
            "[lint.javascript.rules]\nmax-params = { level = \"error\", max = 2, options = [2] }\n",
            &["`options` of rule `max-params`"],
        ),
        (
            "[lint.javascript.categories]\nspeed = \"error\"\n",
            &["speed", "perf"],
        ),
        ("[lint.javascript]\nplugins = [\"reactt\"]\n", &["reactt"]),
    ] {
        let repo = Repo::new(&[("rasp.toml", config), ("a.js", "export {};\n")]);
        let (code, out) = repo.run(&["lint"]);
        assert_eq!(code, 2, "{config}\n{out}");
        for word in said {
            assert!(out.contains(word), "{word} is missing:\n{config}\n{out}");
        }
    }
}

#[test]
fn the_table_wins_over_the_file_beside_it_and_says_so_once() {
    let file = "{ \"rules\": { \"no-var\": \"error\" } }\n";
    let repo = Repo::new(&[(".oxlintrc.json", file), ("a.js", VAR), ("shop/b.js", VAR)]);
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 1, "{out}");
    assert!(!out.contains("no longer read"), "{out}");
    repo.write(
        "rasp.toml",
        "[lint.javascript.rules]\nno-debugger = \"error\"\n",
    );
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 0, "{out}");
    let told = ".oxlintrc.json is no longer read, because rasp.toml has a [lint.javascript] table";
    assert_eq!(out.matches(told).count(), 1, "{out}");
}

#[test]
fn a_folder_with_its_own_table_builds_on_the_one_above_with_extends() {
    let repo = Repo::new(&[
        ("rasp.toml", "[lint.javascript.rules]\nno-var = \"error\"\n"),
        (
            "shop/rasp.toml",
            "[lint.javascript.rules]\neqeqeq = \"error\"\n",
        ),
        ("shop/a.js", VAR),
    ]);
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 0, "{out}");
    repo.write(
        "shop/rasp.toml",
        "[lint.javascript]\nextends = [\"../rasp.toml\"]\n\n[lint.javascript.rules]\neqeqeq = \"error\"\n",
    );
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no-var"), "{out}");
}

#[test]
fn an_oxlintrc_moves_into_rasp_toml_and_finds_the_same() {
    let file = "{\n  // the shop\n  \"$schema\": \"./node_modules/oxlint/configuration_schema.json\",\n  \"plugins\": [\"react\", \"import\"],\n  \"categories\": { \"correctness\": \"warn\" },\n  \"env\": { \"browser\": true },\n  \"globals\": { \"shop\": \"readonly\" },\n  \"ignorePatterns\": [\"dist\"],\n  \"rules\": {\n    \"no-var\": \"deny\",\n    \"eqeqeq\": [\"error\", \"always\", { \"null\": \"ignore\" }],\n    \"max-params\": [2, { \"max\": 2 }],\n    \"no-console\": 0\n  },\n  \"overrides\": [{ \"files\": [\"*.test.js\"], \"rules\": { \"no-var\": \"off\" } }]\n}\n";
    let repo = Repo::new(&[
        (".oxlintrc.json", file),
        ("a.js", VAR),
        ("a.test.js", VAR),
        ("dist/b.js", VAR),
        (
            "c.js",
            "debugger;\nexport const f = (a, b, c) => a == b || c == null;\n",
        ),
    ]);
    let (code, before) = repo.run(&["lint", "--format", "json"]);
    assert_eq!(code, 1, "{before}");
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("finds the same before and after [lint.javascript]"),
        "{out}"
    );
    assert!(!repo.exists(".oxlintrc.json"), "{out}");
    let written: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    let expected: toml::Table = toml::from_str(
        "[lint.javascript]\nplugins = [\"react\", \"import\"]\nenv = { browser = true }\nglobals = { shop = \"readonly\" }\nexclude = [\"dist\"]\ncategories = { correctness = \"warn\" }\n\n[lint.javascript.rules]\nno-var = \"error\"\neqeqeq = { level = \"error\", options = [\"always\", { null = \"ignore\" }] }\nmax-params = { level = \"error\", max = 2 }\nno-console = \"off\"\n\n[[lint.javascript.overrides]]\nfiles = [\"*.test.js\"]\nrules = { no-var = \"off\" }\n",
    )
    .unwrap();
    assert_eq!(written, expected);
    let (_, after) = repo.run(&["lint", "--format", "json"]);
    let found = |text: &str| {
        let report: Value = serde_json::from_str(text).unwrap();
        (
            report["diagnostics"].clone(),
            report["filesChecked"].clone(),
        )
    };
    assert_eq!(found(&after), found(&before));
    let (code, again) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{again}");
    assert!(again.starts_with("Found no knip"), "{again}");
}

#[test]
fn a_setting_without_a_place_in_the_table_keeps_the_old_file() {
    let file =
        "{ \"rules\": { \"no-var\": \"error\", \"no-such-rule\": \"off\" }, \"cache\": true }\n";
    let repo = Repo::new(&[(".oxlintrc.json", file), ("a.js", VAR)]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    for said in [
        "left out rules.no-such-rule: there is no such rule, and it is off",
        "not imported cache: rasp has no setting for it",
    ] {
        assert!(out.contains(said), "{said}:\n{out}");
    }
    assert!(repo.exists(".oxlintrc.json"), "{out}");
}

#[test]
fn the_rules_of_biome_move_over_and_the_ones_without_an_equal_are_named() {
    let biome = "{\n  \"javascript\": { \"globals\": [\"shop\"] },\n  \"linter\": {\n    \"rules\": {\n      \"recommended\": false,\n      \"suspicious\": { \"noDebugger\": \"error\", \"noAlert\": \"off\", \"noAssignInExpressions\": \"error\" },\n      \"correctness\": { \"noUnresolvedImports\": \"error\" },\n      \"style\": { \"noShouting\": \"warn\" }\n    }\n  },\n  \"overrides\": [{ \"includes\": [\"**/*.test.js\"], \"linter\": { \"rules\": { \"suspicious\": { \"noDebugger\": \"off\" } } } }]\n}\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("a.js", "debugger;\n"),
        ("a.test.js", "debugger;\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    for said in [
        "the lint rules of biome.json -> [lint.javascript] in rasp.toml",
        "imported 3 rules that rasp has as well",
        "not imported correctness/noUnresolvedImports: rasp has no equal rule",
        "not imported style/noShouting: not a rule of the Biome that rasp knows",
        "not imported the proof: Biome is not in node_modules",
    ] {
        assert!(out.contains(said), "{said}:\n{out}");
    }
    assert!(repo.exists("biome.json"), "{out}");
    let (code, out) = repo.run(&["lint", "a.js", "a.test.js"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("a.js") && !out.contains("a.test.js"), "{out}");
}

#[test]
fn the_globals_that_biome_knows_by_itself_stay_known() {
    let biome = "{ \"linter\": { \"rules\": { \"recommended\": false, \"correctness\": { \"noUndeclaredVariables\": \"error\" } } } }\n";
    let text = "export const title = () => document.title + process.cwd() + shop.name;\n";
    let repo = Repo::new(&[("biome.json", biome), ("a.js", text)]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("shop") && out.contains("1 error"), "{out}");
    assert!(!out.contains("2 errors"), "{out}");
}

#[test]
fn the_recommended_rules_of_biome_are_carried_over_without_being_written_down() {
    let left = "recommended by Biome, and rasp has no equal rule";
    let query = ("a.graphql", "query Shop {\n  name\n}\n");
    let (code, out) = Repo::new(&[("biome.json", "{}\n"), query]).run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(left), "{out}");
    let repo = Repo::new(&[
        (
            "biome.json",
            "{ \"files\": { \"includes\": [\"**\", \"!dist\"] } }\n",
        ),
        (
            "a.js",
            "export const load = (a) => { a = 1; return a; };\nexport const x = [1, , 2];\n",
        ),
        ("a.html", "<p>Hello</p>\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains(left), "{out}");
    assert!(
        out.contains("correctness/noUnusedImports: no-unused-vars finds it as well"),
        "{out}"
    );
    let config = repo.read("rasp.toml");
    assert!(config.contains("no-sparse-arrays"), "{config}");
    let config: toml::Table = toml::from_str(&config).unwrap();
    let scope = &config["lint"]["javascript"]["exclude"];
    let expected = [toml::Value::String("/dist".to_owned())];
    assert_eq!(scope.as_array().unwrap(), &expected);
}

fn files_with_a_finding_after_the_move(biome: &str, files: &[&str]) -> (Vec<String>, String) {
    let mut all = vec![("biome.json", biome)];
    all.extend(files.iter().map(|file| (*file, "debugger;\n")));
    let repo = Repo::new(&all);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let (_, found) = repo.run(&["lint"]);
    let named = found.lines().filter(|line| files.contains(line));
    let mut named: Vec<String> = named.map(ToOwned::to_owned).collect();
    named.sort();
    (named, repo.read("rasp.toml"))
}

#[test]
fn the_places_of_biome_stay_the_same_places() {
    let only = "\"recommended\": false, \"suspicious\": { \"noDebugger\": \"error\" }";
    for (places, expected) in [
        (
            r#""files": { "includes": ["**", "!gen/**", "gen/keep.ts"] }, "linter": { "rules": { RULES } }"#,
            &["a.js", "a.ts", "gen/keep.ts", "src/a.test.ts", "src/a.ts"][..],
        ),
        (
            r#""files": { "includes": ["**/*.ts", "!**/*.test.ts"] }, "linter": { "rules": { RULES } }"#,
            &["a.ts", "gen/a.ts", "gen/keep.ts", "src/a.ts"],
        ),
        (
            r#""files": { "includes": ["*.ts"] }, "linter": { "rules": { RULES } }"#,
            &["a.ts"],
        ),
        (
            r#""files": { "includes": ["src/**"] }, "linter": { "includes": ["**", "!**/*.test.ts"], "rules": { RULES } }"#,
            &["src/a.ts"],
        ),
        (
            r#""files": { "ignore": ["gen"] }, "linter": { "rules": { RULES } }"#,
            &["a.js", "a.ts", "src/a.test.ts", "src/a.ts"],
        ),
    ] {
        let biome = format!("{{ {} }}\n", places.replace("RULES", only));
        let files = [
            "a.js",
            "a.ts",
            "gen/a.ts",
            "gen/keep.ts",
            "src/a.test.ts",
            "src/a.ts",
        ];
        let (found, config) = files_with_a_finding_after_the_move(&biome, &files);
        assert_eq!(found, expected, "{places}\n{config}");
    }
}

#[test]
fn a_later_override_of_biome_wins_over_an_earlier_one() {
    let rules =
        "\"rules\": { \"recommended\": false, \"suspicious\": { \"noDebugger\": \"error\" } }";
    let back = r#"{ "rules": { "suspicious": { "noDebugger": "error" } } }"#;
    for (first, second) in [
        (r#"{ "enabled": false }"#, r#"{ "enabled": true }"#),
        (
            r#"{ "rules": { "suspicious": { "noDebugger": "off" } } }"#,
            back,
        ),
    ] {
        let biome = format!(
            "{{ \"linter\": {{ {rules} }}, \"overrides\": [{{ \"includes\": [\"old/**\", \"a.ts\"], \"linter\": {first} }}, {{ \"includes\": [\"old/new/**\"], \"linter\": {second} }}] }}\n"
        );
        let files = ["a.ts", "b/a.ts", "old/a.ts", "old/new/a.ts"];
        let (found, config) = files_with_a_finding_after_the_move(&biome, &files);
        assert_eq!(found, ["b/a.ts", "old/new/a.ts"], "{config}");
    }
}

#[test]
fn an_override_of_biome_stays_inside_of_the_files_that_its_linter_reads() {
    let rules = "\"linter\": { \"rules\": { \"style\": { \"noVar\": \"error\" } } }";
    for (beside, includes, said) in [
        (
            "\"files\": { \"includes\": [\"**\", \"!old\"] }",
            "**/*.test.ts",
            None,
        ),
        (
            "\"assist\": { \"actions\": { \"source\": { \"organizeImports\": \"on\" } } }",
            "**/*.test.ts",
            None,
        ),
        (
            "\"files\": { \"includes\": [\"**\", \"!old\"] }",
            "{src,tests}/*.test.ts",
            Some("not imported overrides[0].includes {src,tests}/*.test.ts: its rules are on"),
        ),
    ] {
        let config = format!(
            "{{ {beside}, \"linter\": {{ \"includes\": [\"src/**\"], \"rules\": {{ \"preset\": \"none\" }} }},\n  \"overrides\": [{{ \"includes\": [\"{includes}\"], {rules} }}] }}\n"
        );
        let repo = Repo::new(&[
            ("biome.json", &config),
            ("package.json", "{ \"name\": \"shop\" }\n"),
            ("src/a.test.ts", "export var a = 1;\n"),
            ("tests/a.test.ts", "export var a = 1;\n"),
        ]);
        let (code, out) = repo.run(&["config", "migrate"]);
        assert_eq!(code, 0, "{out}");
        let (_, found) = repo.run(&["lint"]);
        assert!(found.contains("src/a.test.ts"), "{beside}: {found}");
        assert_eq!(
            found.contains("tests/a.test.ts"),
            said.is_some(),
            "{beside}: {found}"
        );
        match said {
            Some(said) => assert!(out.contains(said), "{out}"),
            None => assert!(!out.contains("overrides[0]"), "{out}"),
        }
    }
}

#[test]
fn an_override_of_biome_sorts_no_imports_outside_of_the_files_of_assist() {
    let biome = "{ \"linter\": { \"enabled\": false }, \"formatter\": { \"enabled\": false },\n  \"assist\": { \"includes\": [\"src/**\"], \"actions\": { \"source\": { \"organizeImports\": \"off\" } } },\n  \"overrides\": [{ \"includes\": [\"**/*.test.ts\"], \"assist\": { \"actions\": { \"source\": { \"organizeImports\": \"on\" } } } }] }\n";
    let text =
        "import { b } from \"./b\";\nimport { a } from \"./a\";\n\nexport const c = [a, b];\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("package.json", "{ \"name\": \"shop\" }\n"),
        ("src/a.test.ts", text),
        ("tests/a.test.ts", text),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let (_, found) = repo.run(&["lint"]);
    assert!(found.contains("src/a.test.ts"), "{found}");
    assert!(!found.contains("tests/a.test.ts"), "{found}");
}

#[test]
fn an_override_of_biome_for_the_imports_alone_is_not_held_against_the_linter() {
    let biome = "{ \"formatter\": { \"enabled\": false }, \"linter\": { \"includes\": [\"src/**\"] },\n  \"assist\": { \"actions\": { \"source\": { \"organizeImports\": \"off\" } } },\n  \"overrides\": [{ \"includes\": [\"tests/**\"], \"assist\": { \"actions\": { \"source\": { \"organizeImports\": \"on\" } } } }] }\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("package.json", "{ \"name\": \"shop\" }\n"),
        ("src/a.js", "export const a = 1;\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("Biome does not look at these files"), "{out}");
}

#[test]
fn options_that_only_an_override_of_biome_sets_are_not_forgotten() {
    let biome = "{ \"linter\": { \"rules\": { \"recommended\": false, \"suspicious\": { \"noDoubleEquals\": \"error\" } } }, \"overrides\": [{ \"includes\": [\"new/**\"], \"linter\": { \"rules\": { \"suspicious\": { \"noDoubleEquals\": { \"level\": \"error\", \"options\": { \"ignoreNull\": false } } } } } }] }\n";
    let text = "export const same = (a) => a == null;\n";
    let repo = Repo::new(&[("biome.json", biome), ("a.js", text), ("new/a.js", text)]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("new/a.js") && out.contains("1 error"), "{out}");
}

#[test]
fn unused_parameters_are_found_only_where_biome_looks_for_them() {
    let text = "export function second(first, last) {\n  return last;\n}\nexport function third(_first, { left, ...rest }) {\n  return rest;\n}\n";
    for (own, count) in [
        (
            "\"noUnusedVariables\": \"error\", \"noUnusedFunctionParameters\": \"error\"",
            1,
        ),
        ("\"noUnusedVariables\": \"error\"", 0),
    ] {
        let biome = format!(
            "{{ \"linter\": {{ \"rules\": {{ \"recommended\": false, \"correctness\": {{ {own} }} }} }} }}\n"
        );
        let repo = Repo::new(&[("biome.json", &biome), ("a.js", text)]);
        let (code, out) = repo.run(&["config", "migrate"]);
        assert_eq!(code, 0, "{out}");
        let (_, out) = repo.run(&["lint"]);
        let found = out.lines().filter(|line| line.contains("no-unused-vars"));
        assert_eq!(found.count(), count, "{own}: {out}");
    }
}

#[test]
fn a_group_with_every_rule_on_takes_in_the_rules_for_libraries() {
    let index_key = "biome/no-array-index-key";
    for (linter, is_on) in [
        (r#""rules": { "suspicious": { "preset": "all" } }"#, true),
        (r#""rules": { "preset": "all" }"#, true),
        (r#""rules": { "preset": "recommended" }"#, false),
        (
            r#""domains": { "react": "none" }, "rules": { "suspicious": { "preset": "all" } }"#,
            false,
        ),
        (
            r#""domains": { "react": "all" }, "rules": { "preset": "none" }"#,
            true,
        ),
    ] {
        let config = format!("{{ \"linter\": {{ {linter} }} }}\n");
        let repo = Repo::new(&[("biome.json", &config), ("a.js", "export const a = 1;\n")]);
        let (code, out) = repo.run(&["config", "migrate"]);
        assert_eq!(code, 0, "{linter}: {out}");
        let moved = repo.exists("rasp.toml").then(|| repo.read("rasp.toml"));
        let moved = moved.unwrap_or_default();
        assert_eq!(moved.contains(index_key), is_on, "{linter}: {moved}");
        let rest = "suspicious/noReactSpecificProps";
        let names_the_rest = out.lines().any(|line| {
            line.contains(rest) && line.contains("for a library that is not in package.json")
        });
        let takes_all = linter.contains(r#""preset": "all""#);
        assert_eq!(names_the_rest, takes_all, "{linter}: {out}");
    }
}

const WHAT_BIOME_LEAVES_ALONE: &str = "export { late };
export const first = () => second() + late;
function second(): number {
  return third;
}
const third = 1;
const late = 2;
export const nothing = () => undefined;
export class Empty {}
export class Built {
  constructor() {
    first();
  }
}
let { a, b } = { a: 1, b: 2 };
a = b;
export const both = () => a + b;
";
const WHAT_BIOME_REPORTS: &str = r#"export const early = soon;
const soon = 1;
let unset = undefined;
unset = 1;
export { unset };
let once = 2;
export const twice = once * 2;
export class Names {
  static first = "a";
}
"#;

#[test]
fn rules_that_find_more_than_those_of_biome_are_moved_with_options() {
    let repo = Repo::new(&[
        (
            "biome.json",
            "{ \"linter\": { \"rules\": { \"preset\": \"none\",\n  \"complexity\": { \"noStaticOnlyClass\": \"error\", \"noUselessUndefined\": \"error\" },\n  \"correctness\": { \"noInvalidUseBeforeDeclaration\": \"error\" },\n  \"style\": { \"useConst\": \"error\" } } } }\n",
        ),
        ("left.ts", WHAT_BIOME_LEAVES_ALONE),
        ("found.ts", WHAT_BIOME_REPORTS),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let (_, out) = repo.run(&["lint", "left.ts"]);
    let rules = [
        "no-use-before-define",
        "no-useless-undefined",
        "prefer-const",
        "no-extraneous-class",
    ];
    for rule in rules {
        assert!(!out.contains(rule), "{rule}: {out}");
    }
    let (_, out) = repo.run(&["lint", "found.ts"]);
    for rule in rules {
        assert!(out.contains(rule), "{rule}: {out}");
    }
}

#[test]
fn globals_of_an_override_and_type_queries_move_along() {
    let repo = Repo::new(&[
        (
            "biome.json",
            "{ \"linter\": { \"rules\": { \"preset\": \"none\",\n  \"correctness\": { \"noUndeclaredVariables\": \"error\" },\n  \"style\": { \"noCommonJs\": \"error\", \"useImportType\": \"error\" } } },\n  \"overrides\": [{ \"includes\": [\"server/**\"], \"javascript\": { \"globals\": [\"Server\"] } }] }\n",
        ),
        ("server/a.ts", "Server.start();\n"),
        ("page/a.ts", "Server.start();\n"),
        (
            "left.ts",
            "import shop = require(\"shop\");\nexport const open = (it: typeof import(\"shop\")) => it === shop;\n",
        ),
        ("found.ts", "export const shop = require(\"shop\");\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let (_, out) = repo.run(&["lint", "server/a.ts", "left.ts"]);
    for rule in ["no-undef", "no-require-imports", "consistent-type-imports"] {
        assert!(!out.contains(rule), "{rule}: {out}");
    }
    let (_, out) = repo.run(&["lint", "page/a.ts"]);
    assert!(out.contains("no-undef"), "{out}");
    let (_, out) = repo.run(&["lint", "found.ts"]);
    assert!(out.contains("no-require-imports"), "{out}");
}

#[test]
fn names_of_files_and_single_declarations_are_still_checked_after_the_move() {
    let repo = Repo::new(&[
        (
            "biome.json",
            "{ \"linter\": { \"rules\": { \"preset\": \"none\",\n  \"complexity\": { \"noUselessCatchBinding\": \"error\", \"useArraySome\": \"error\" },\n  \"style\": {\n    \"useSingleVarDeclarator\": \"error\",\n    \"useFilenamingConvention\": { \"level\": \"error\", \"options\": { \"filenameCases\": [\"kebab-case\", \"snake_case\"] } }\n  } } } }\n",
        ),
        ("good-name.ts", "export const one = 1;\n"),
        ("good_name.ts", "export const two = 2;\n"),
        ("badName.ts", "export const three = 3;\n"),
        (
            "found.ts",
            "let a = 1, b = 2;\na += 1;\nb += 1;\ntry {\n  a += b;\n} catch (error) {\n  b = 0;\n}\nexport const has = [a].findIndex((x) => x === b) !== -1;\n",
        ),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let mut left = out.lines().filter(|line| line.contains("not imported"));
    assert!(left.all(|line| line.contains("the proof")), "{out}");
    let (_, out) = repo.run(&["lint", "good-name.ts", "good_name.ts"]);
    assert!(!out.contains("use-filenaming-convention"), "{out}");
    let (_, out) = repo.run(&["lint", "badName.ts"]);
    assert!(out.contains("use-filenaming-convention"), "{out}");
    let (_, out) = repo.run(&["lint", "found.ts"]);
    for rule in ["one-var", "prefer-optional-catch-binding", "use-array-some"] {
        assert!(out.contains(rule), "{rule}: {out}");
    }
}

#[test]
fn a_biome_config_without_linter_is_nothing_to_move() {
    let repo = Repo::new(&[(
        "biome.jsonc",
        "{ // off\n  \"linter\": { \"enabled\": false } }\n",
    )]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("lint rules"), "{out}");
    let config = repo.read("rasp.toml");
    assert!(!config.contains("lint"), "{config}");
}

const SCREEN: &str = r#"import { useState, useEffect } from "react";

type Props = { rows: any; name?: string };

export function Screen({ rows, name }: Props) {
  const [count, setCount] = useState(0);
  let title = name!.trim();
  useEffect(() => {
    setCount(rows.length);
  }, []);
  const add = () => setCount(count + 1);
  return (
    <section>
      <div onClick={add}>{title == "" ? "none" : title}</div>
      <img src="/logo.png" />
      <button onClick={add}>Add</button>
      <a href="https://example.com" target="_blank">Site</a>
      <ul>
        {rows.map((row) => (
          <li>{row.name}</li>
        ))}
      </ul>
    </section>
  );
}
"#;
const OF_THE_SCREEN: [&str; 12] = [
    "typescript/no-explicit-any",
    "typescript/no-non-null-assertion",
    "eqeqeq",
    "prefer-const",
    "react/jsx-key",
    "react/exhaustive-deps",
    "jsx-a11y/alt-text",
    "react/button-has-type",
    "jsx-a11y/click-events-have-key-events",
    "jsx-a11y/no-static-element-interactions",
    "react/jsx-no-target-blank",
    "sort-imports",
];

fn levels(level: impl Fn(&str) -> Option<&'static str>) -> String {
    let rules: String = OF_THE_SCREEN
        .iter()
        .filter_map(|rule| Some(format!("\"{rule}\" = \"{}\"\n", level(rule)?)))
        .collect();
    format!(
        "[lint.javascript]\nplugins = [\"jsx-a11y\", \"react\", \"typescript\"]\ncategories = {{ correctness = \"off\" }}\n\n[lint.javascript.rules]\n{rules}"
    )
}

fn reported(config: &str) -> (i32, Vec<&'static str>, String) {
    let repo = Repo::new(&[("rasp.toml", config), ("src/screen.tsx", SCREEN)]);
    let (code, out) = repo.run(&["lint"]);
    let found = OF_THE_SCREEN
        .into_iter()
        .filter(|rule| {
            let name = rule.rsplit('/').next().unwrap();
            out.contains(&format!("/{name}"))
        })
        .collect();
    (code, found, out)
}

#[test]
fn every_rule_for_a_react_screen_is_set_in_rasp_toml_alone() {
    let (code, found, out) = reported(&levels(|_| None));
    assert_eq!(code, 0, "{out}");
    assert!(found.is_empty(), "{found:?}\n{out}");
    let (code, found, out) = reported(&levels(|_| Some("error")));
    assert_eq!(code, 1, "{out}");
    assert_eq!(found, OF_THE_SCREEN, "{out}");
    for one in OF_THE_SCREEN {
        let only = |level| levels(move |rule| (rule == one).then_some(level));
        let (code, found, out) = reported(&only("warn"));
        assert_eq!((code, found), (0, vec![one]), "{out}");
        let (code, found, out) = reported(&only("error"));
        assert_eq!((code, found), (1, vec![one]), "{out}");
        let without = levels(|rule| Some(if rule == one { "off" } else { "error" }));
        let (code, found, out) = reported(&without);
        let others: Vec<&str> = OF_THE_SCREEN
            .into_iter()
            .filter(|rule| *rule != one)
            .collect();
        assert_eq!((code, found), (1, others), "without {one}:\n{out}");
    }
}

#[test]
fn rules_for_a_language_without_files_and_rules_about_biome_json_keep_nothing() {
    let biome = "{ \"linter\": { \"rules\": { \"preset\": \"none\", \"suspicious\": { \"noEmptyBlock\": \"error\", \"noDuplicateFields\": \"error\", \"noQuickfixBiome\": \"error\" } } }, \"assist\": { \"actions\": { \"source\": { \"organizeImports\": \"on\", \"useSortedKeys\": \"on\" } } } }\n";
    let text = ("a.js", "export const a = 1;\n");
    let repo = Repo::new(&[("biome.json", biome), text]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("suspicious/noDuplicateFields, suspicious/noEmptyBlock: for a language that this project has no files of or does not lint"),
        "{out}"
    );
    assert!(
        out.contains("suspicious/noQuickfixBiome: about biome.json itself"),
        "{out}"
    );
    assert!(
        out.contains("not imported source/useSortedKeys: rasp has nothing like it"),
        "{out}"
    );
    assert!(!out.contains("not imported assist"), "{out}");
    let repo = Repo::new(&[("biome.json", biome), text, ("a.css", "a {}\n")]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("imported 1 rule for CSS, HTML or JSON into [rules], which `rasp check` runs"),
        "{out}"
    );
    let moved: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    assert_eq!(moved["rules"]["css-empty-block"].as_str(), Some("error"));
}

#[test]
fn the_rules_for_css_move_to_the_rules_of_rasp_check() {
    let biome = r#"{
  "files": { "includes": ["**", "!old"] },
  "linter": { "rules": { "preset": "none",
    "correctness": { "noUnknownUnit": "error", "noUnknownFunction": { "level": "warn", "options": { "ignore": ["shop"] } } },
    "style": { "noDescendingSpecificity": "error" },
    "suspicious": { "noUselessEscapeInString": "error", "noEmptyBlock": "off" } } },
  "overrides": [{ "includes": ["legacy/**"], "linter": { "rules": { "style": { "noDescendingSpecificity": "off" } } } }]
}
"#;
    let text = "nav a { width: 1pixels; }\na { width: shop(1); }\n";
    let own = "[rules]\nno-em-dash = \"error\"\n\n[[overrides]]\nfiles = [\"*.md\"]\nrules = { no-em-dash = \"off\" }\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("rasp.toml", own),
        ("a.css", text),
        ("old/a.css", text),
        ("legacy/a.css", text),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let moved: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    let rules: toml::Table = toml::from_str(
        "no-em-dash = \"error\"\ncss-descending-specificity = \"error\"\ncss-unknown-function = { level = \"warn\", ignore = [\"shop\"] }\ncss-unknown-unit = \"error\"\ncss-useless-escape-in-string = \"error\"\n",
    )
    .unwrap();
    assert_eq!(moved["rules"].as_table(), Some(&rules), "{out}");
    assert_eq!(moved["overrides"].as_array().unwrap().len(), 3, "{out}");
    let (code, out) = repo.run(&["check", "--format", "compact"]);
    assert_eq!(code, 1, "{out}");
    let found: Vec<&str> = out.lines().filter(|line| line.contains("[css-")).collect();
    assert_eq!(found.len(), 3, "{out}");
    assert!(found.iter().all(|line| !line.starts_with("old/")), "{out}");
    let before = repo.read("rasp.toml");
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(repo.read("rasp.toml"), before, "{out}");
}

#[test]
fn a_rule_that_biome_also_runs_on_html_moves_twice_when_there_is_html_to_check() {
    let rules = "\"linter\": { \"rules\": { \"preset\": \"none\", \"a11y\": { \"useHtmlLang\": \"error\" } } }";
    let moved = |biome: &str, page: &str| {
        let text = ("a.jsx", "export const a = <p>Hello</p>;\n");
        let repo = Repo::new(&[("biome.json", biome), text, (page, "<html></html>\n")]);
        let (code, out) = repo.run(&["config", "migrate"]);
        assert_eq!(code, 0, "{out}");
        assert!(!out.contains("not imported a11y/useHtmlLang"), "{out}");
        let moved: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
        let of_html = moved
            .get("rules")
            .and_then(|rules| rules.get("html-html-lang"));
        let of_jsx = &moved["lint"]["javascript"]["rules"]["jsx-a11y/html-has-lang"];
        assert_eq!(of_jsx.as_str(), Some("error"), "{out}");
        of_html.and_then(toml::Value::as_str).map(str::to_owned)
    };
    let both = format!("{{ {rules} }}\n");
    assert_eq!(moved(&both, "index.html").as_deref(), Some("error"));
    assert_eq!(moved(&both, "index.txt"), None);
    let off = format!("{{ {rules}, \"html\": {{ \"linter\": {{ \"enabled\": false }} }} }}\n");
    assert_eq!(moved(&off, "index.html"), None);
}

#[test]
fn a_rule_keeps_its_level_in_the_group_an_older_biome_had_it_in() {
    for (group, level) in [
        ("style", "error"),
        ("suspicious", "error"),
        ("style", "off"),
    ] {
        let biome = format!(
            "{{ \"linter\": {{ \"rules\": {{ \"preset\": \"none\", \"{group}\": {{ \"noVar\": \"{level}\" }} }} }}, \"assist\": {{ \"enabled\": false }} }}\n"
        );
        let repo = Repo::new(&[("biome.json", &biome), ("a.js", "export const a = 1;\n")]);
        let (code, out) = repo.run(&["config", "migrate"]);
        assert_eq!(code, 0, "{out}");
        let moved: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
        let rules = &moved["lint"]["javascript"]["rules"];
        assert_eq!(rules["no-var"].as_str(), Some(level), "{out}");
    }
}

#[test]
fn a_rule_that_finds_less_than_the_one_of_biome_is_named_and_keeps_the_file() {
    let config = |level: &str| {
        format!(
            r#"{{ "linter": {{ "rules": {{ "preset": "none",
  "correctness": {{ "noVueReservedProps": "{level}", "noUnresolvedImports": "{level}" }},
  "suspicious": {{ "noVar": "error" }} }} }},
  "assist": {{ "enabled": false }}, "formatter": {{ "enabled": false }} }}
"#
        )
    };
    let rest = "not imported the rest of correctness/noVueReservedProps: the equal rule is on, but it finds less than Biome's";
    let none = "not imported correctness/noUnresolvedImports: rasp has no equal rule";
    for (level, is_narrower) in [("error", true), ("off", false)] {
        let repo = Repo::new(&[
            ("biome.json", &config(level)),
            ("a.js", "export const a = 1;\n"),
        ]);
        let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(out.contains(rest), is_narrower, "{out}");
        assert_eq!(out.contains(none), is_narrower, "{out}");
        assert!(
            out.contains("1 rule that rasp has as well") || !is_narrower,
            "{out}"
        );
        assert!(repo.exists("biome.json"), "{out}");
        let moved: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
        let rules = &moved["lint"]["javascript"]["rules"];
        assert_eq!(
            rules["vue/no-reserved-props"].as_str(),
            Some(level),
            "{out}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_rule_stricter_than_the_one_of_biome_is_named_and_a_lost_finding_keeps_the_file() {
    use std::os::unix::fs::PermissionsExt as _;

    let found = |rule: &str| {
        format!("{{ \"category\": \"lint/{rule}\", \"location\": {{ \"path\": \"a.ts\" }} }}")
    };
    let cases = [
        (found("style/noVar"), false),
        (
            format!(
                "{}, {}",
                found("style/noVar"),
                found("suspicious/noDebugger")
            ),
            true,
        ),
    ];
    for (reported, is_kept) in cases {
        let biome = "{ \"linter\": { \"rules\": { \"preset\": \"none\",\n  \"style\": { \"noVar\": \"error\" },\n  \"suspicious\": { \"noDebugger\": \"error\", \"useAwait\": \"error\" } } },\n  \"assist\": { \"enabled\": false }, \"formatter\": { \"enabled\": false } }\n";
        let repo = Repo::new(&[
            ("biome.json", biome),
            ("package.json", "{ \"name\": \"shop\" }\n"),
            (
                "a.ts",
                "var one = 1;\nexport const load = async () => one;\n",
            ),
            (".gitignore", "node_modules\n"),
            (
                "node_modules/.bin/biome",
                &format!("#!/bin/sh\necho '{{ \"diagnostics\": [{reported}] }}'\n"),
            ),
        ]);
        let program = repo.root.join("node_modules/.bin/biome");
        std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains(
                "stricter than before: require-await finds more than Biome's useAwait, in a.ts"
            ),
            "{out}"
        );
        assert_eq!(
            out.contains("only Biome: noDebugger in a.ts"),
            is_kept,
            "{out}"
        );
        assert_eq!(repo.exists("biome.json"), is_kept, "{out}");
    }
}

#[test]
fn a_rule_of_biome_that_skips_a_kind_of_files_in_rasp_is_named() {
    const NOT_JS: &str = "rasp finds it in TypeScript, not in the JavaScript files";
    const NOT_TS: &str = "rasp finds it in JavaScript, not in the TypeScript files";
    let text = "export class Tea {\n  pour() {\n    const self = this;\n    return self;\n  }\n  get cup() {\n    this.pour();\n  }\n}\n";
    let explicit = "{ \"linter\": { \"rules\": { \"preset\": \"none\", \"complexity\": { \"noUselessThisAlias\": \"error\" }, \"suspicious\": { \"useGetterReturn\": \"error\" } } } }\n";
    let recommended = "{ \"linter\": { \"enabled\": true } }\n";
    for (config, file, said, not_said) in [
        (
            explicit,
            "a.js",
            format!("not imported complexity/noUselessThisAlias: {NOT_JS}"),
            NOT_TS,
        ),
        (
            recommended,
            "a.js",
            format!("left out complexity/noUselessThisAlias, suspicious/noTsIgnore: {NOT_JS}"),
            NOT_TS,
        ),
        (
            explicit,
            "a.ts",
            format!("not imported suspicious/useGetterReturn: {NOT_TS}"),
            NOT_JS,
        ),
        (
            recommended,
            "a.ts",
            format!("left out suspicious/useGetterReturn: {NOT_TS}"),
            NOT_JS,
        ),
    ] {
        let repo = Repo::new(&[
            ("biome.json", config),
            ("package.json", "{ \"name\": \"shop\" }\n"),
            (file, text),
        ]);
        let (code, out) = repo.run(&["config", "migrate"]);
        assert_eq!(code, 0, "{file}: {out}");
        assert!(out.contains(&said), "{file}: {out}");
        assert!(!out.contains(not_said), "{file}: {out}");
        let builtins = "suspicious/noShadowRestrictedNames: rasp finds it for names such as undefined and NaN, not for the other builtins";
        assert_eq!(out.contains(builtins), config == recommended, "{out}");
        let found = repo.run(&["lint"]).1;
        let is_typescript = file == "a.ts";
        assert_eq!(found.contains("no-this-alias"), is_typescript, "{found}");
        assert_eq!(found.contains("getter-return"), !is_typescript, "{found}");
    }
}

#[test]
fn what_the_rules_of_biome_find_anew_is_named_without_biome() {
    let repo = Repo::new(&[
        (
            "biome.json",
            "{ \"linter\": { \"rules\": { \"preset\": \"none\", \"complexity\": { \"noUselessUndefinedInitialization\": \"error\" }, \"suspicious\": { \"noRedeclare\": \"error\" } } } }\n",
        ),
        ("package.json", "{ \"name\": \"shop\" }\n"),
        (
            "a.ts",
            "export function tea(a: number) {\n  if (a) return undefined;\n  const escape = a;\n  return escape;\n}\n",
        ),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("new findings of the imported rules: unicorn/no-useless-undefined in 1 file;"),
        "{out}"
    );
}

#[cfg(unix)]
#[test]
fn a_finding_that_a_comment_of_biome_turns_off_is_named() {
    use std::os::unix::fs::PermissionsExt as _;
    let repo = Repo::new(&[
        (
            "biome.json",
            "{ \"linter\": { \"rules\": { \"recommended\": false, \"suspicious\": { \"noDebugger\": \"error\" } } } }\n",
        ),
        (
            "a.ts",
            "// biome-ignore lint/suspicious/noDebugger: for the tea\ndebugger;\n",
        ),
        (".gitignore", "node_modules\n"),
        (
            "node_modules/.bin/biome",
            "#!/bin/sh\necho '{ \"diagnostics\": [] }'\n",
        ),
    ]);
    let program = repo.root.join("node_modules/.bin/biome");
    std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    for said in [
        "as strict as before: no-debugger finds more than Biome's noDebugger, in a.ts",
        "a `biome-ignore` comment turns off only the rules whose name starts with `biome/`",
    ] {
        assert!(out.contains(said), "{said}:\n{out}");
    }
}

#[test]
fn five_rules_say_nothing_about_code_that_is_right() {
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "[lint.javascript]\nplugins = [\"jsx-a11y\", \"react\", \"typescript\", \"unicorn\"]\n\n[lint.javascript.categories]\ncorrectness = \"off\"\n\n[lint.javascript.rules]\nno-loop-func = \"error\"\n\"jsx-a11y/autocomplete-valid\" = \"error\"\n\"react/rules-of-hooks\" = \"error\"\n\"typescript/no-invalid-void-type\" = \"error\"\n\"unicorn/prefer-dom-node-text-content\" = \"error\"\n",
        ),
        (
            "right.tsx",
            "export const ready = Promise.withResolvers<void>();\nexport const title = async (page: Page) => page.locator(\"main\").innerText();\nexport function collect(links: string[]) {\n  const found = new Set<string>();\n  const use = (link: string) => found.add(link);\n  for (const link of links) use(link);\n  return found;\n}\nexport function follow(names: string[], on: (name: string, held: () => void) => void) {\n  let held = \"\";\n  for (const name of names) on(name, () => { held = name; });\n  return () => held;\n}\nexport const field = (\n  <>\n    <input autoComplete=\"nickname\" />\n    <input autoComplete=\"section-gift shipping work email\" />\n    <input autoComplete=\"username webauthn\" />\n  </>\n);\n",
        ),
        (
            "wrong.tsx",
            "import { use } from \"react\";\nexport const ready = load<void>();\nexport const title = (node: HTMLElement) => node.innerText;\nexport function collect(wish: Promise<string>) {\n  return use(wish);\n}\nexport function follow(names: string[], on: (name: string, held: () => string) => void) {\n  let held = \"\";\n  for (const name of names) {\n    on(name, () => held);\n    held = name;\n  }\n}\nexport const field = (\n  <>\n    <input autoComplete=\"nick\" />\n    <input autoComplete=\"home nickname\" />\n  </>\n);\n",
        ),
    ]);
    let (code, out) = repo.run(&["lint", "--format", "json"]);
    assert_eq!(code, 1, "{out}");
    assert!(!out.contains("right.tsx"), "{out}");
    let found = |rule: &str| out.matches(&format!("/{rule}\"")).count();
    assert!(found("no-invalid-void-type") > 0, "{out}");
    assert!(found("prefer-dom-node-text-content") > 0, "{out}");
    assert!(found("rules-of-hooks") > 0, "{out}");
    assert!(found("no-loop-func") > 0, "{out}");
    assert!(out.matches("valid value for").count() > 1, "{out}");
}

#[test]
fn one_rule_stands_for_several_of_biome_and_stays_on_while_one_of_them_is() {
    let biome = "{ \"linter\": { \"rules\": { \"preset\": \"none\",\n  \"complexity\": { \"noForEach\": \"error\" },\n  \"suspicious\": { \"noConfusingLabels\": \"error\", \"noGlobalIsNan\": \"error\", \"noGlobalIsFinite\": \"warn\" },\n  \"style\": { \"useNumberNamespace\": \"off\" } } },\n  \"assist\": { \"enabled\": false }, \"formatter\": { \"enabled\": false },\n  \"overrides\": [\n    { \"includes\": [\"old/**\"], \"linter\": { \"rules\": { \"suspicious\": { \"noGlobalIsNan\": \"off\" } } } },\n    { \"includes\": [\"made/**\"], \"linter\": { \"rules\": { \"suspicious\": { \"noGlobalIsNan\": \"off\", \"noGlobalIsFinite\": \"off\" } } } } ] }\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("package.json", "{ \"name\": \"shop\" }\n"),
        ("a.js", "export const a = 1;\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let config: toml::Table = toml::from_str(&repo.read("rasp.toml")).unwrap();
    let own = &config["lint"]["javascript"];
    let numbers = "unicorn/prefer-number-properties";
    assert_eq!(own["rules"][numbers].as_str(), Some("error"));
    assert_eq!(
        own["rules"]["unicorn/no-array-for-each"].as_str(),
        Some("error")
    );
    assert_eq!(own["rules"]["no-labels"]["allowLoop"].as_bool(), Some(true));
    let overrides = own["overrides"].as_array().unwrap();
    assert_eq!(overrides[0]["rules"][numbers].as_str(), Some("warn"));
    assert_eq!(overrides[1]["rules"][numbers].as_str(), Some("off"));
}

#[test]
fn a_lint_rule_reaches_every_file_that_the_includes_of_biome_name() {
    for (includes, has_libs) in [
        ("\"**\", \"src/special.js\"", true),
        ("\"**\", \"!libs\", \"libs/keep.js\"", false),
    ] {
        let biome = format!(
            "{{ \"linter\": {{ \"includes\": [{includes}], \"rules\": {{ \"preset\": \"none\", \"suspicious\": {{ \"noVar\": \"error\" }} }} }},\n  \"assist\": {{ \"enabled\": false }}, \"formatter\": {{ \"enabled\": false }} }}\n"
        );
        let repo = Repo::new(&[("biome.json", &biome), ("a.js", VAR), ("libs/b.js", VAR)]);
        let (code, out) = repo.run(&["config", "migrate"]);
        assert_eq!(code, 0, "{out}");
        assert!(!out.contains("takes files back in"), "{out}");
        let (code, out) = repo.run(&["lint"]);
        assert_eq!(code, 1, "{includes}:\n{out}");
        assert!(out.contains("a.js"), "{includes}:\n{out}");
        assert_eq!(out.contains("b.js"), has_libs, "{includes}:\n{out}");
    }
}

#[test]
fn a_linter_that_is_off_does_not_delete_the_rest_of_the_biome_config() {
    for rest in [
        "\"linter\": { \"enabled\": false }, \"assist\": { \"actions\": { \"source\": { \"useSortedKeys\": \"on\" } } }",
        "\"linter\": { \"enabled\": false }, \"overrides\": [{ \"includes\": [\"src/**\"], \"linter\": { \"enabled\": true, \"rules\": { \"suspicious\": { \"noVar\": \"error\" } } } }]",
        "\"linter\": { \"rules\": { \"correctness\": { \"noUnknownUnit\": \"error\" } } }, \"javascript\": { \"linter\": { \"enabled\": false } }, \"assist\": { \"enabled\": false }",
    ] {
        let repo = Repo::new(&[
            ("biome.json", &format!("{{ {rest} }}\n")),
            ("src/a.js", "export const a = 1;\n"),
        ]);
        let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("not imported"), "{rest}:\n{out}");
        assert!(repo.exists("biome.json"), "{rest}:\n{out}");
    }
}

#[test]
fn an_override_of_biome_that_changes_options_or_turns_a_rule_on_again_moves_too() {
    let biome = r#"{
  "linter": { "rules": { "preset": "none",
    "style": { "useFilenamingConvention": { "level": "error", "options": { "filenameCases": ["PascalCase", "kebab-case"] } } },
    "suspicious": { "noVar": "error" } } },
  "overrides": [
    { "includes": ["src/**"], "linter": { "rules": { "suspicious": { "noVar": "off" } } } },
    { "includes": ["src/new/**"], "linter": { "rules": { "suspicious": { "noVar": "error" } } } },
    { "includes": ["src/pages/**"], "linter": { "rules": { "style": { "useFilenamingConvention": { "level": "error", "options": { "filenameCases": ["kebab-case"] } } } } } }
  ],
  "assist": { "enabled": false }, "formatter": { "enabled": false }
}
"#;
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("src/old.js", VAR),
        ("src/new/a.js", VAR),
        ("src/pages/Home.js", "export const a = 1;\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = repo.run(&["lint", "--format", "json"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("src/new/a.js"), "{out}");
    assert!(out.contains("src/pages/Home.js"), "{out}");
    assert!(!out.contains("src/old.js"), "{out}");
}

#[test]
fn options_of_biome_that_rasp_lint_refuses_leave_no_broken_config() {
    let biome = "{ \"linter\": { \"rules\": { \"preset\": \"none\", \"style\": { \"useFilenamingConvention\": { \"level\": \"error\", \"options\": { \"filenameCases\": \"kebab\" } } } } },\n  \"assist\": { \"enabled\": false }, \"formatter\": { \"enabled\": false } }\n";
    let repo = Repo::new(&[("biome.json", biome), ("a.js", "export const a = 1;\n")]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("filenameCases has an incorrect type"), "{out}");
    assert!(repo.exists("biome.json"), "{out}");
    assert!(!repo.read("rasp.toml").contains("lint"), "{out}");
    let (code, out) = repo.run(&["lint"]);
    assert_eq!(code, 0, "{out}");
}

#[cfg(unix)]
#[test]
fn a_second_run_deletes_the_biome_config_that_the_first_one_moved() {
    use std::os::unix::fs::PermissionsExt as _;

    let biome = "{ \"linter\": { \"rules\": { \"preset\": \"none\", \"a11y\": { \"useAltText\": \"error\" } } },\n  \"assist\": { \"enabled\": false }, \"formatter\": { \"enabled\": false } }\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("package.json", "{ \"name\": \"shop\" }\n"),
        ("a.jsx", "export const A = () => <a href=\"#\">top</a>;\n"),
        (".gitignore", "node_modules\n"),
        (
            "node_modules/.bin/biome",
            "#!/bin/sh\necho '{ \"diagnostics\": [] }'\n",
        ),
    ]);
    let program = repo.root.join("node_modules/.bin/biome");
    std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("turned off jsx-a11y/anchor-is-valid"), "{out}");
    assert!(out.contains("rerun with --remove-sources"), "{out}");
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(!repo.exists("biome.json"), "{out}");
}

#[test]
fn what_an_override_of_biome_leaves_out_keeps_its_css_rules() {
    let biome = r#"{
  "linter": { "rules": { "preset": "none", "correctness": { "noUnknownUnit": "error" } } },
  "overrides": [{ "includes": ["legacy/**", "!legacy/kept/**"], "linter": { "rules": { "correctness": { "noUnknownUnit": "off" } } } }]
}
"#;
    let text = "a { width: 1pixels; }\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("legacy/a.css", text),
        ("legacy/kept/a.css", text),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    let (_, out) = repo.run(&["check", "--format", "compact"]);
    let found: Vec<&str> = out.lines().filter(|line| line.contains("[css-")).collect();
    assert_eq!(found.len(), 1, "{out}");
    assert!(found[0].starts_with("legacy/kept/a.css"), "{out}");
}

#[test]
fn a_rule_of_biome_reaches_only_files_that_every_list_of_includes_names() {
    let set = "\"rules\": { \"preset\": \"none\", \"suspicious\": { \"noVar\": \"error\" } }";
    let again = "\"rules\": { \"suspicious\": { \"noVar\": \"error\" } }";
    for (biome, found, not_found) in [
        (
            format!("\"linter\": {{ \"includes\": [\"**\", \"!*.js\"], {set} }}"),
            "src/b.js",
            "a.js",
        ),
        (
            format!(
                "\"files\": {{ \"includes\": [\"src/**\"] }}, \"linter\": {{ \"includes\": [\"**/*.js\"], {set} }}"
            ),
            "src/b.js",
            "a.js",
        ),
        (
            format!(
                "\"files\": {{ \"includes\": [\"**\", \"!src/gen/**\"] }}, \"linter\": {{ \"rules\": {{ \"preset\": \"none\" }} }}, \"overrides\": [{{ \"includes\": [\"src/**\"], \"linter\": {{ {again} }} }}]"
            ),
            "src/b.js",
            "src/gen/c.js",
        ),
        (
            format!(
                "\"files\": {{ \"includes\": [\"src/**\"] }}, \"linter\": {{ \"rules\": {{ \"preset\": \"none\" }} }}, \"overrides\": [{{ \"includes\": [\"**/*.js\"], \"linter\": {{ {again} }} }}]"
            ),
            "src/gen/c.js",
            "a.js",
        ),
    ] {
        let biome = format!(
            "{{ {biome}, \"assist\": {{ \"enabled\": false }}, \"formatter\": {{ \"enabled\": false }} }}\n"
        );
        let repo = Repo::new(&[
            ("biome.json", &biome),
            ("a.js", VAR),
            ("src/b.js", VAR),
            ("src/gen/c.js", VAR),
        ]);
        let (code, out) = repo.run(&["config", "migrate"]);
        assert_eq!(code, 0, "{out}");
        let (code, out) = repo.run(&["lint", "--format", "json"]);
        assert_eq!(code, 1, "{biome}:\n{out}");
        let names = |file: &str| out.contains(&format!("\"{file}\""));
        assert!(names(found) && !names(not_found), "{biome}:\n{out}");
    }
}

#[test]
fn includes_of_biome_that_cannot_be_joined_are_named() {
    let biome = "{ \"files\": { \"includes\": [\"{src,lib}/**\"] }, \"linter\": { \"includes\": [\"**/a*/**\"] } }\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("a.js", VAR),
        ("a.css", "a {\n  width: 1pixels;\n}\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("have to match at once"), "{out}");
    assert!(repo.exists("biome.json"), "{out}");
}

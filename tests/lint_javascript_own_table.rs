use std::path::PathBuf;
use std::process::Command;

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
        let report: serde_json::Value = serde_json::from_str(text).unwrap();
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
    let biome = "{\n  \"javascript\": { \"globals\": [\"shop\"] },\n  \"linter\": {\n    \"rules\": {\n      \"recommended\": false,\n      \"suspicious\": { \"noDebugger\": \"error\", \"noAlert\": \"off\", \"noAssignInExpressions\": \"error\" },\n      \"style\": { \"noShouting\": \"warn\" }\n    }\n  },\n  \"overrides\": [{ \"includes\": [\"**/*.test.js\"], \"linter\": { \"rules\": { \"suspicious\": { \"noDebugger\": \"off\" } } } }]\n}\n";
    let repo = Repo::new(&[
        ("biome.json", biome),
        ("a.js", "debugger;\n"),
        ("a.test.js", "debugger;\n"),
    ]);
    let (code, out) = repo.run(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, 0, "{out}");
    for said in [
        "the lint rules of biome.json -> [lint.javascript] in rasp.toml",
        "imported 2 rules that rasp has as well",
        "not imported suspicious/noAssignInExpressions: rasp has no equal rule",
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
fn the_recommended_rules_of_biome_are_carried_over_without_being_written_down() {
    let repo = Repo::new(&[
        (
            "biome.json",
            "{ \"files\": { \"includes\": [\"**\", \"!dist\"] } }\n",
        ),
        (
            "a.js",
            "export const load = (a) => { a = 1; return a; };\nexport const x = [1, , 2];\n",
        ),
    ]);
    let (code, out) = repo.run(&["config", "migrate"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("recommended by Biome, and rasp has no equal rule"),
        "{out}"
    );
    assert!(
        out.contains("correctness/noUnusedImports: no-unused-vars finds it as well"),
        "{out}"
    );
    let config = repo.read("rasp.toml");
    assert!(config.contains("no-sparse-arrays"), "{config}");
    let config: toml::Table = toml::from_str(&config).unwrap();
    let scope = &config["lint"]["javascript"]["overrides"][0]["exclude_files"];
    let expected = ["dist", "dist/**"].map(|glob| toml::Value::String(glob.to_owned()));
    assert_eq!(scope.as_array().unwrap(), &expected);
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

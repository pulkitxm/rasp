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
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Self { _dir: dir, root }
    }

    fn output(&self, args: &[&str]) -> (Option<i32>, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        let out = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        (output.status.code(), out)
    }

    fn rasp(&self, args: &[&str]) -> String {
        let (code, out) = self.output(args);
        assert_eq!(code, Some(0), "rasp {args:?} failed:\n{out}");
        out
    }

    fn migrate(&self) -> String {
        self.rasp(&["config", "migrate", "--remove-sources"])
    }

    fn settings(&self) -> toml::Table {
        self.read("rasp.toml").parse().unwrap()
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn exists(&self, path: &str) -> bool {
        self.root.join(path).exists()
    }
}

#[cfg(feature = "js")]
#[test]
fn a_prettier_config_in_javascript_moves_and_its_file_stays() {
    for (name, export) in [
        ("prettier.config.mjs", "export default"),
        (".prettierrc.js", "module.exports ="),
    ] {
        let config = format!("{export} {{ singleQuote: true }};\n");
        let repo = Repo::new(&[
            (name, &config),
            (".prettierignore", "made/\n"),
            ("a.ts", "export const a = 'b';\n"),
        ]);
        let out = repo.migrate();
        assert!(
            out.contains("imported singleQuote, 1 excluded pattern"),
            "{out}"
        );
        assert!(
            out.contains(&format!(
                "left out {name}: rasp does not delete this config"
            )),
            "{out}"
        );
        let fmt = &repo.settings()["fmt"];
        assert_eq!(fmt["single_quote"].as_bool(), Some(true), "{out}");
        assert_eq!(fmt["exclude"][0].as_str(), Some("made/"), "{out}");
        assert!(repo.exists(name), "{out}");
        assert!(!repo.exists(".prettierignore"), "{out}");
    }
}

#[test]
fn a_shared_prettier_config_that_is_not_installed_stops_no_other_move() {
    let package = "{ \"name\": \"shop\", \"prettier\": \"@shop/prettier-config\" }\n";
    let repo = Repo::new(&[
        ("package.json", package),
        (".prettierignore", "made/\n"),
        ("_typos.toml", "[default.extend-words]\nshopr = \"shopr\"\n"),
    ]);
    let out = repo.migrate();
    for said in [
        "not imported `prettier` in package.json: ",
        "@shop/prettier-config",
        "not imported .prettierignore: it stays beside the config that was not read",
        "removed _typos.toml",
    ] {
        assert!(out.contains(said), "{said} is missing:\n{out}");
    }
    assert_eq!(repo.read("package.json"), package);
    assert!(repo.exists(".prettierignore"));
    assert!(!repo.settings().contains_key("fmt"), "{out}");
}

#[test]
fn an_override_of_prettier_that_does_nothing_is_named() {
    let repo = Repo::new(&[(
        ".prettierrc.yaml",
        "semi: false\noverrides:\n  - files: '*.md'\n  - options:\n      semi: true\n",
    )]);
    let out = repo.migrate();
    assert!(
        out.contains("left out overrides[0]: it sets nothing for its files"),
        "{out}"
    );
    assert!(
        out.contains("left out overrides[1]: it names no files"),
        "{out}"
    );
}

#[test]
fn an_oxfmt_config_is_named_and_a_prettier_config_beside_it_changes_nothing() {
    let repo = Repo::new(&[
        (".oxfmtrc.json", "{ \"semi\": false }\n"),
        (".prettierrc", "{ \"singleQuote\": true }\n"),
        ("biome.json", "{ \"linter\": { \"enabled\": false } }\n"),
        ("a.ts", "export const a = 1\n"),
    ]);
    let out = repo.migrate();
    for said in [
        "not imported the whole file: [fmt] has no style with the defaults of oxfmt",
        "not imported .prettierrc: `rasp fmt` follows .oxfmtrc.json and never read it here",
    ] {
        assert!(out.contains(said), "{said} is missing:\n{out}");
    }
    for kept in [".oxfmtrc.json", ".prettierrc", "biome.json"] {
        assert!(repo.exists(kept), "{kept} is gone:\n{out}");
    }
    assert!(!repo.exists("rasp.toml"), "{out}");
}

#[cfg(feature = "js")]
const SHOP: [(&str, &str); 4] = [
    (
        "package.json",
        "{ \"name\": \"shop\", \"main\": \"src/index.ts\", \"devDependencies\": { \"knip\": \"5\" } }\n",
    ),
    ("src/index.ts", "export const a = 1;\n"),
    ("src/old.ts", "export const b = 1;\n"),
    ("src/dead.ts", "export const c = 1;\n"),
];

#[cfg(feature = "js")]
#[test]
fn a_knip_config_in_code_that_stays_is_not_a_new_finding() {
    let config = "export default { ignore: ['src/old.ts'], treatConfigHintsAsErrors: true };\n";
    let repo = Repo::new(&[&SHOP[..], &[("knip.config.ts", config)]].concat());
    let out = repo.migrate();
    for said in [
        "not imported treatConfigHintsAsErrors: rasp has no setting for it",
        "`rasp deadcode` finds the same before and after [deadcode]: 1 finding",
        "kept knip.config.ts: 1 setting not imported",
    ] {
        assert!(out.contains(said), "{said} is missing:\n{out}");
    }
    let ignore = &repo.settings()["deadcode"]["ignore"];
    assert_eq!(ignore[0].as_str(), Some("src/old.ts"), "{out}");
}

#[cfg(feature = "js")]
#[test]
fn code_in_a_knip_config_that_rasp_does_not_run_is_named_and_the_file_stays() {
    let config = "const shared = require('./shared');\nconst old = ['src/old.ts'];\nmodule.exports = {\n  ignore: old,\n  ignoreDependencies: [...shared.names, 'left-pad'],\n  rules: { files: process.env.CI ? 'error' : 'warn', types: undefined },\n  vitest() {},\n};\nmodule.exports.ignoreBinaries = ['made'];\n";
    let repo = Repo::new(&[&SHOP[..], &[("knip.js", config)]].concat());
    let out = repo.migrate();
    for line in [5, 6, 7, 9] {
        let said = format!("not imported line {line}: it is code that rasp does not run");
        assert!(out.contains(&said), "{said} is missing:\n{out}");
    }
    assert!(
        out.contains("kept knip.js: 4 settings not imported"),
        "{out}"
    );
    assert_eq!(repo.read("knip.js"), config);
}

#[cfg(feature = "js")]
#[test]
fn settings_of_knip_that_rasp_cannot_take_are_named() {
    let config = "{\n  \"ignoreExportsUsedInFile\": { \"interface\": true, \"thing\": true },\n  \"vitest\": { \"config\": \"v.ts\", \"setup\": \"s.ts\" },\n  \"jest\": 1,\n  \"workspaces\": { \"web\": true }\n}\n";
    let repo = Repo::new(&[&SHOP[..], &[("knip.json", config)]].concat());
    let out = repo.migrate();
    for said in [
        "not imported ignoreExportsUsedInFile.thing: ",
        "not imported vitest.setup: ",
        "not imported jest: ",
        "not imported workspaces.\"web\": ",
        "kept knip.json: 4 settings not imported",
    ] {
        assert!(out.contains(said), "{said} is missing:\n{out}");
    }
}

#[test]
fn a_second_run_gives_the_width_of_flake8_to_ruff_format_no_more() {
    let repo = Repo::new(&[
        (
            "pyproject.toml",
            "[tool.black]\ntarget-version = [\"py311\"]\n",
        ),
        (
            ".flake8",
            "[flake8]\nmax-line-length = 160\nselect = E,ABC\n",
        ),
    ]);
    let out = repo.migrate();
    assert!(
        out.contains("kept .flake8: 1 setting not imported"),
        "{out}"
    );
    let first = repo.read("pyproject.toml");
    let ruff = first.parse::<toml::Table>().unwrap()["tool"]["ruff"].clone();
    assert_eq!(ruff["line-length"].as_integer(), Some(88), "{first}");
    let width = &ruff["lint"]["pycodestyle"]["max-line-length"];
    assert_eq!(width.as_integer(), Some(160), "{first}");
    drop(repo.migrate());
    assert_eq!(repo.read("pyproject.toml"), first);
}

#[test]
fn a_default_of_black_that_ruff_has_set_otherwise_is_named() {
    let project = "[tool.black]\ntarget-version = [\"py311\"]\n\n[tool.ruff]\nline-length = 120\n\n[tool.ruff.format]\nquote-style = 'single'\nindent-style = 'space'\n";
    let repo = Repo::new(&[("pyproject.toml", project)]);
    let out = repo.migrate();
    for said in [
        "not imported line-length = 88 (Black's default): pyproject.toml already sets it to 120",
        "not imported format.quote-style = \"double\" (Black's default): pyproject.toml already sets it to \"single\"",
        "kept [tool.black] in pyproject.toml: 2 settings not imported",
    ] {
        assert!(out.contains(said), "{said} is missing:\n{out}");
    }
}

#[test]
fn the_local_plugins_of_flake8_are_named() {
    let config = "[flake8]\nselect = E\n\n[flake8:local-plugins]\nextension =\n    SHOP = tools.checks:Shop\n";
    let repo = Repo::new(&[(".flake8", config)]);
    let out = repo.migrate();
    assert!(
        out.contains("not imported extension in [flake8:local-plugins]: ruff runs no plugins"),
        "{out}"
    );
    assert_eq!(repo.read(".flake8"), config);
}

#[test]
fn comments_that_do_not_go_over_are_counted() {
    let repo = Repo::new(&[
        (
            "_typos.toml",
            "# names\n[default.extend-words]\nshopr = \"shopr\" # a shop\n",
        ),
        (
            "setup.cfg",
            "[flake8]\n# why\nselect = E\n\n# of the package\n[metadata]\nname = shop\n",
        ),
    ]);
    let out = repo.migrate();
    for said in [
        "removed _typos.toml; the 2 comments in it did not go over",
        "removed [flake8] from setup.cfg; the comment in it did not go over",
    ] {
        assert!(out.contains(said), "{said} is missing:\n{out}");
    }
    assert_eq!(
        repo.read("setup.cfg"),
        "# of the package\n[metadata]\nname = shop\n"
    );
}

#[test]
fn every_settings_file_at_the_top_is_named() {
    let repo = Repo::new(&[
        (".editorconfig", "root = true\n"),
        ("rustfmt.toml", "max_width = 90\n"),
        (".golangci.yml", "version: \"2\"\n"),
        (".yamllint", "extends: default\n"),
        (".pylintrc", "[MAIN]\n"),
        ("cspell.json", "{}\n"),
        ("pyproject.toml", "[tool.codespell]\nskip = \"a\"\n"),
        ("package.json", "{ \"stylelint\": {} }\n"),
        (".prettierrc", "{ \"semi\": false }\n"),
        (".prettierrc.toml", "semi = true\n"),
        ("setup.cfg", "[flake8]\nselect = E\n"),
        (".flake8", "[flake8]\nselect = F\n"),
    ]);
    let out = repo.rasp(&["config", "migrate"]);
    for said in [
        "rasp reads .editorconfig, rustfmt.toml where they are, so keep them",
        "not read .golangci.yml: rasp does not import the settings of golangci-lint, so keep it for as long as you run golangci-lint",
        "not read .yamllint: ",
        "not read .pylintrc: ",
        "not read cspell.json: ",
        "not read [tool.codespell] in pyproject.toml: ",
        "not read `stylelint` in package.json: ",
        "not read .prettierrc.toml: Prettier reads .prettierrc and stops there, so nothing of it is in rasp.toml",
        "not imported [flake8] in .flake8: Flake8 reads only the first config it finds, [flake8] in setup.cfg, so delete this one by hand",
    ] {
        assert!(out.contains(said), "{said} is missing:\n{out}");
    }
}

#[test]
fn a_merge_key_in_yaml_counts_as_it_does_for_the_old_tool() {
    let prettier = "overrides:\n  - files: \"*.md\"\n    options: &wide\n      semi: false\n  - files: \"*.ts\"\n    options:\n      <<: *wide\n      singleQuote: true\n";
    let eslint = "overrides:\n  - files: [\"*.js\"]\n    rules: &all\n      no-console: error\nrules:\n  <<: *all\n  eqeqeq: error\n";
    let repo = Repo::new(&[
        (".prettierrc.yaml", prettier),
        (".eslintrc.yml", eslint),
        ("a.ts", "export const a = 'b'\n"),
    ]);
    let before = repo.rasp(&["fmt", "--check"]);
    assert!(before.contains("0 files need formatting"), "{before}");
    let out = repo.migrate();
    let settings = repo.settings();
    let options = &settings["fmt"]["overrides"][1]["options"];
    assert_eq!(options["semi"].as_bool(), Some(false), "{out}");
    assert_eq!(options["single_quote"].as_bool(), Some(true), "{out}");
    let rules = settings["lint"]["javascript"]["rules"].as_table().unwrap();
    assert!(
        rules.contains_key("no-console") && rules.contains_key("eqeqeq"),
        "{out}"
    );
    for gone in [".prettierrc.yaml", ".eslintrc.yml"] {
        assert!(!repo.exists(gone), "{gone} is still there:\n{out}");
    }
}

#[cfg(feature = "js")]
#[test]
fn an_oxlint_config_with_comments_stops_no_other_move() {
    let eslint = "{ \"rules\": { \"no-console\": \"error\" } }\n";
    let repo = Repo::new(&[
        (".eslintrc.json", eslint),
        (
            ".oxlintrc.json",
            "{\n  // why\n  \"rules\": { \"eqeqeq\": \"error\" }\n}\n",
        ),
        (".prettierrc", "{ \"semi\": false }\n"),
    ]);
    let (code, out) = repo.output(&["config", "migrate", "--remove-sources"]);
    assert_eq!(code, Some(2), "{out}");
    for said in [
        "not imported the whole file: .oxlintrc.json has comments",
        "kept .eslintrc.json: 1 setting not imported",
        "removed .prettierrc",
        "removed .oxlintrc.json; the comment in it did not go over",
    ] {
        assert!(out.contains(said), "{said} is missing:\n{out}");
    }
    assert_eq!(repo.read(".eslintrc.json"), eslint);
}

#[test]
fn a_parser_of_prettier_with_two_names_moves_under_the_name_in_the_schema() {
    let config =
        "{ \"overrides\": [{ \"files\": \"*.js\", \"options\": { \"parser\": \"flow\" } }] }\n";
    let repo = Repo::new(&[(".prettierrc", config), ("a.js", "const a = 1;\n")]);
    let out = repo.migrate();
    assert!(!repo.exists(".prettierrc"), "{out}");
    let options = &repo.settings()["fmt"]["overrides"][0]["options"];
    assert_eq!(options["parser"].as_str(), Some("babel"), "{out}");
}

#[test]
fn a_parser_of_a_plugin_stops_no_other_option_of_prettier() {
    let config = "{ \"semi\": false, \"overrides\": [{ \"files\": \"*.html\", \"options\": { \"parser\": \"go-template\" } }] }\n";
    let repo = Repo::new(&[(".prettierrc", config), ("a.js", "const a = 1;\n")]);
    let out = repo.migrate();
    assert!(
        out.contains("left out overrides[0].parser \"go-template\": rasp has no such parser"),
        "{out}"
    );
    assert_eq!(
        repo.settings()["fmt"]["semi"].as_bool(),
        Some(false),
        "{out}"
    );
}

#[test]
fn a_default_of_isort_that_ruff_has_set_otherwise_is_named() {
    let project =
        "[tool.isort]\nprofile = \"black\"\n\n[tool.ruff.lint.isort]\nlength-sort = true\n";
    let repo = Repo::new(&[("pyproject.toml", project)]);
    let out = repo.migrate();
    for said in [
        "not imported lint.isort.length-sort = false (isort's default): pyproject.toml already sets it to true",
        "left out split-on-trailing-comma = false (isort's default): ruff keeps an import that ends with a comma on several lines",
        "kept [tool.isort] in pyproject.toml: 1 setting not imported",
    ] {
        assert!(out.contains(said), "{said} is missing:\n{out}");
    }
}

#[test]
fn files_that_only_black_or_only_flake8_leaves_out_stay_with_the_other_one() {
    let wide = "import os\nx = {  'a':1 }\n";
    let repo = Repo::new(&[
        (
            "pyproject.toml",
            "[tool.black]\nline-length = 88\nextend-exclude = \"/(docs|both)/\"\n",
        ),
        (
            ".flake8",
            "[flake8]\nmax-line-length = 88\nextend-exclude = tests,both\nhang-closing = true\n",
        ),
        ("docs/a.py", wide),
        ("tests/a.py", wide),
        ("both/a.py", wide),
    ]);
    let out = repo.migrate();
    let project = repo.read("pyproject.toml").parse::<toml::Table>().unwrap();
    let ruff = &project["tool"]["ruff"];
    for (found, expected) in [
        (&ruff["extend-exclude"], "both"),
        (&ruff["format"]["exclude"], "**/docs/**"),
        (&ruff["lint"]["exclude"], "**/tests/**"),
    ] {
        assert_eq!(found.as_array().unwrap().len(), 1, "{out}");
        assert_eq!(found[0].as_str(), Some(expected), "{out}");
    }
    let lint = repo.output(&["lint", "--format", "json"]).1;
    assert!(
        lint.contains("docs/a.py") && !lint.contains("tests/a.py") && !lint.contains("both/a.py"),
        "{lint}"
    );
    let fmt = repo.output(&["fmt", "--check"]).1;
    assert!(
        fmt.contains("tests/a.py") && !fmt.contains("docs/a.py") && !fmt.contains("both/a.py"),
        "{fmt}"
    );
    let before = repo.read("pyproject.toml");
    let second = repo.migrate();
    assert!(
        second.contains("kept .flake8: 1 setting not imported"),
        "{second}"
    );
    assert_eq!(repo.read("pyproject.toml"), before, "{second}");
}

#[test]
fn a_config_further_down_that_would_be_formatted_another_way_stops_the_move() {
    let below = "module.exports = {\n    tabWidth: 4,\n};\n";
    let repo = Repo::new(&[
        (".prettierrc", "{ \"tabWidth\": 2 }\n"),
        ("fixtures/.prettierrc.js", below),
    ]);
    let out = repo.migrate();
    assert!(
        out.contains("`rasp fmt` would find something else, so .prettierrc stays in use"),
        "{out}"
    );
    assert!(out.contains("only after: fixtures/.prettierrc.js"), "{out}");
    assert!(repo.exists(".prettierrc") && !repo.exists("rasp.toml"));
}

#[test]
fn a_removed_config_that_git_never_saw_can_be_brought_back() {
    let prettier = "{ \"semi\": false }\n";
    let typos = "[default.extend-words]\nteh = \"teh\"\n";
    let repo = Repo::new(&[(".prettierrc", prettier), ("typos.toml", typos)]);
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(&repo.root)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    drop(git(&["add", "typos.toml"]));
    let out = repo.migrate();
    assert!(
        out.contains("removed typos.toml\n"),
        "git knows this one:\n{out}"
    );
    let (_, after) = out
        .split_once("removed .prettierrc; git had no copy of it, and `git show ")
        .unwrap_or_else(|| panic!("no way back is named:\n{out}"));
    let (name, rest) = after.split_once(' ').unwrap();
    assert!(rest.starts_with("> .prettierrc` brings it back\n"), "{out}");
    assert_eq!(git(&["show", name]), prettier);
}

#[test]
fn a_package_json_that_loses_its_key_beside_an_ignore_file_can_be_brought_back() {
    let package = "{ \"name\": \"shop\", \"prettier\": { \"semi\": false } }\n";
    let repo = Repo::new(&[
        ("package.json", package),
        (".prettierignore", "made\n"),
        ("a.js", "a()\n"),
    ]);
    let out = repo.migrate();
    for name in ["package.json", ".prettierignore"] {
        let way_back = format!("> {name}` brings it back");
        assert!(out.contains(&way_back), "{name}\n{out}");
    }
}

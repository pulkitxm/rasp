use std::path::{Path, PathBuf};
use std::process::Command;

const RASP: &str = env!("CARGO_BIN_EXE_rasp");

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

    fn rasp_with(&self, args: &[&str], path: Option<&Path>) -> (i32, String) {
        let mut command = Command::new(RASP);
        let configured = command
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR");
        let output = match path {
            Some(path) => configured.env("PATH", path).output(),
            None => configured.output(),
        }
        .unwrap();
        (
            output.status.code().unwrap_or(-1),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        )
    }

    fn rasp(&self, args: &[&str]) -> String {
        let (code, out) = self.rasp_with(args, None);
        assert_eq!(code, 0, "rasp {args:?} failed:\n{out}");
        out
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn exists(&self, path: &str) -> bool {
        self.root.join(path).exists()
    }
}

#[test]
fn black_isort_and_flake8_move_into_pyproject_and_the_old_configs_go() {
    let repo = Repo::new(&[
        (
            "pyproject.toml",
            "[project]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[tool.black]\nline-length = 100\nskip-string-normalization = true\nextend-exclude = '''\n/(\n  \\.venv\n  | generated\n)/\n'''\n\n[tool.isort]\nprofile = \"black\"\nknown_first_party = [\"shop\"]\n",
        ),
        (
            ".flake8",
            "[flake8]\nmax-line-length = 100\nextend-ignore = E203\n",
        ),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(
        out.contains("line-length = 100, format.quote-style = \"preserve\""),
        "{out}"
    );
    assert!(
        out.contains("removed [tool.black] from pyproject.toml"),
        "{out}"
    );
    assert!(
        out.contains("removed [tool.isort] from pyproject.toml"),
        "{out}"
    );
    assert!(out.contains("removed .flake8"), "{out}");
    assert!(!repo.exists(".flake8"));
    assert_eq!(
        repo.read("pyproject.toml"),
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[tool.ruff]\nline-length = 100\nextend-exclude = [\".venv\", \"generated\"]\n\n[tool.ruff.format]\nquote-style = \"preserve\"\n\n[tool.ruff.lint]\nselect = [\"E\", \"F\", \"W\"]\nignore = [\"E203\"]\nextend-select = [\"I\"]\n\n[tool.ruff.lint.isort]\nknown-first-party = [\"shop\"]\n"
    );
}

#[test]
fn setup_cfg_settings_go_to_ruff_toml_and_anything_unmapped_is_named() {
    let repo = Repo::new(&[
        (
            "setup.cfg",
            "[metadata]\nname = shop\n\n[flake8]\nmax-line-length = 79\nmax-complexity = 12\nselect = E,F,W,C90,B,B950\nper-file-ignores =\n    __init__.py:F401\n    tests/*:S101\ndocstring-convention = google\nhang-closing = true\n\n[isort]\nknown_first_party = shop\nline_length = 79\n",
        ),
        ("shop/__init__.py", "from shop.cart import total\n"),
        ("shop/cart.py", "def total(items):\n    return sum(items)\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(
        out.contains("not imported select B950: ruff does not implement it"),
        "{out}"
    );
    assert!(
        out.contains("not imported hang-closing = true: ruff has no equivalent"),
        "{out}"
    );
    assert!(
        out.contains("left out line-length = 79: ruff wraps imports at line-length"),
        "{out}"
    );
    assert!(
        out.contains("kept [flake8] in setup.cfg: 2 settings not imported"),
        "{out}"
    );
    assert!(out.contains("removed [isort] from setup.cfg"), "{out}");
    let setup = repo.read("setup.cfg");
    assert!(setup.contains("[flake8]"), "{setup}");
    assert!(!setup.contains("[isort]"), "{setup}");
    let ruff = repo.read("ruff.toml");
    for line in [
        "line-length = 79",
        "select = [\"E\", \"F\", \"W\", \"C90\", \"B\"]",
        "\"__init__.py\" = [\"F401\"]",
        "\"tests/*\" = [\"S101\"]",
        "[lint.mccabe]\nmax-complexity = 12",
        "[lint.pydocstyle]\nconvention = \"google\"",
        "[lint.isort]\nknown-first-party = [\"shop\"]",
    ] {
        assert!(ruff.contains(line), "{line} is missing:\n{ruff}");
    }
    drop(repo.rasp(&["lint", "shop"]));
}

#[test]
fn a_setting_ruff_already_has_is_kept_and_reported() {
    let repo = Repo::new(&[(
        "pyproject.toml",
        "[tool.black]\nline-length = 100\n\n[tool.ruff]\nline-length = 88\n",
    )]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(
        out.contains("not imported line-length = 100: pyproject.toml already sets it to 88"),
        "{out}"
    );
    assert!(out.contains("kept [tool.black] in pyproject.toml"), "{out}");
    assert!(repo.read("pyproject.toml").contains("[tool.black]"));
}

#[test]
fn eslintrc_rules_plugins_and_overrides_become_an_oxlintrc() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            "{\n  // comments are allowed\n  \"root\": true,\n  \"env\": { \"browser\": true },\n  \"plugins\": [\"@typescript-eslint\", \"react-hooks\"],\n  \"extends\": [\"eslint:recommended\", \"airbnb\"],\n  \"ignorePatterns\": \"dist/\",\n  \"rules\": {\n    \"no-debugger\": 2,\n    \"@typescript-eslint/no-explicit-any\": [\"warn\"],\n    \"react-hooks/exhaustive-deps\": \"error\",\n    \"no-restricted-syntax\": [\"error\", \"WithStatement\"]\n  },\n  \"overrides\": [{ \"files\": \"*.test.ts\", \"rules\": { \"no-console\": \"off\" } }]\n}\n",
        ),
        ("src/app.ts", "export const app = 1;\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(
        out.contains("not imported extends airbnb: a shared config whose rules are not expanded"),
        "{out}"
    );
    assert!(
        out.contains("not imported rule no-restricted-syntax: oxlint does not implement it"),
        "{out}"
    );
    assert!(
        out.contains("kept .eslintrc.json: 2 settings not imported"),
        "{out}"
    );
    let mut written: serde_json::Value =
        serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    let rules = written["rules"].as_object_mut().unwrap();
    assert_eq!(rules.len(), 57, "{rules:?}");
    rules.retain(|name, _| name.contains('/') || name == "no-debugger");
    assert_eq!(
        written,
        serde_json::json!({
            "plugins": ["typescript", "unicorn", "oxc", "react"],
            "env": { "browser": true },
            "ignorePatterns": ["dist/"],
            "rules": {
                "no-debugger": "error",
                "typescript/no-explicit-any": "warn",
                "react/exhaustive-deps": "error"
            },
            "overrides": [{ "files": ["*.test.ts"], "rules": { "no-console": "off" } }]
        })
    );
    drop(repo.rasp(&["lint", "src"]));
}

#[test]
fn eslint_settings_that_oxlint_cannot_read_are_named_and_left_out() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            r#"{ "settings": { "react": { "version": "detect" }, "next": { "rootDir": 5 }, "jsx-a11y": { "components": { "Link": "a" }, "attributes": 1 } }, "rules": { "no-var": "error" } }"#,
        ),
        ("src/app.js", "export const app = 1;\n"),
    ]);
    let out = repo.rasp(&["config", "migrate"]);
    for lost in [
        "settings next.rootDir: oxlint cannot read `5`",
        "settings jsx-a11y.attributes: oxlint cannot read `1`",
    ] {
        assert!(out.contains(&format!("not imported {lost}")), "{out}");
    }
    assert!(out.contains("settings react.version"), "{out}");
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(
        written["settings"],
        serde_json::json!({ "jsx-a11y": { "components": { "Link": "a" } } })
    );
    drop(repo.rasp(&["lint", "src"]));
}

#[test]
fn rules_of_next_get_the_name_that_oxlint_reads() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            r#"{ "rules": { "@next/next/no-img-element": "warn", "@next/next/no-head-element": "off" } }"#,
        ),
        (
            "src/app.jsx",
            "export const App = () => <img src=\"/a.png\" alt=\"\" />;\n",
        ),
    ]);
    drop(repo.rasp(&["config", "migrate"]));
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(
        written["rules"],
        serde_json::json!({
            "nextjs/no-head-element": "off",
            "nextjs/no-img-element": "warn"
        })
    );
    let out = repo.rasp(&["lint", "src"]);
    assert!(out.contains("no-img-element"), "{out}");
    assert!(!out.contains("not found"), "{out}");
}

#[test]
fn a_react_version_with_only_numbers_is_kept() {
    let repo = Repo::new(&[(
        ".eslintrc.json",
        r#"{ "settings": { "react": { "version": "18.2" } } }"#,
    )]);
    drop(repo.rasp(&["config", "migrate"]));
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(written["settings"]["react"]["version"], "18.2");
}

#[test]
fn a_fully_imported_package_json_config_is_removed_from_package_json() {
    let repo = Repo::new(&[(
        "package.json",
        "{\n  \"name\": \"shop\",\n  \"eslintConfig\": {\n    \"rules\": { \"no-debugger\": \"error\" }\n  },\n  \"private\": true\n}\n",
    )]);
    let preview = repo.rasp(&["config", "migrate", "--dry-run", "--remove-sources"]);
    assert!(preview.contains("+++ b/.oxlintrc.json"), "{preview}");
    assert!(preview.contains("-  \"eslintConfig\": {"), "{preview}");
    assert!(!repo.exists(".oxlintrc.json"), "a dry run writes nothing");
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(
        out.contains("removed `eslintConfig` from package.json"),
        "{out}"
    );
    assert_eq!(
        repo.read("package.json"),
        "{\n  \"name\": \"shop\",\n  \"private\": true\n}\n"
    );
    assert_eq!(
        repo.read(".oxlintrc.json"),
        "{\n  \"rules\": {\n    \"no-debugger\": \"error\"\n  }\n}\n"
    );
}

#[cfg(unix)]
#[test]
fn a_flat_config_without_node_prints_the_command_to_run() {
    let repo = Repo::new(&[("eslint.config.mjs", "export default [];\n")]);
    let bin = repo.root.parent().unwrap().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let git = String::from_utf8(
        Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    std::os::unix::fs::symlink(git.trim(), bin.join("git")).unwrap();
    let (code, out) = repo.rasp_with(&["config", "migrate"], Some(&bin));
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("not imported eslint.config.mjs: a JavaScript config, which needs Node to read; install Node and run `npx @oxlint/migrate@"),
        "{out}"
    );
    assert!(!repo.exists(".oxlintrc.json"));
}

#[cfg(unix)]
#[test]
fn a_flat_config_whose_imports_are_missing_says_to_install_them() {
    use std::os::unix::fs::PermissionsExt as _;
    let repo = Repo::new(&[(
        "eslint.config.js",
        "import js from \"@eslint/js\";\nexport default [js.configs.recommended];\n",
    )]);
    let bin = repo.root.parent().unwrap().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let npx = bin.join("npx");
    std::fs::write(
        &npx,
        "#!/bin/sh\necho \"Error [ERR_MODULE_NOT_FOUND]: Cannot find package '@eslint/js'\" >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&npx, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let (code, out) = repo.rasp_with(&["config", "migrate"], Some(Path::new(&path)));
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("It loads eslint.config.js with Node, so every package eslint.config.js imports must be installed: run your package manager's install, then rasp config migrate again"),
        "{out}"
    );
    assert!(!repo.exists(".oxlintrc.json"));
}

#[test]
fn a_repo_without_old_configs_has_nothing_to_migrate() {
    let repo = Repo::new(&[("README.md", "# shop\n")]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(
        out.starts_with("Found no ESLint, Black, isort or Flake8 config to migrate in "),
        "{out}"
    );
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn an_eslintrc_with_comments_and_plain_values_is_read_as_eslint_reads_it() {
    let text = "// the rules\n{\n  /* all of them */\n  rules: {\n    \"no-var\": error, // \"always\"\n    \"no-script-url\": [\"error\"],\n  },\n  globals: { \"a//b\": true }\n}\n";
    let repo = Repo::new(&[(".eslintrc", text)]);
    let _out = repo.rasp(&["config", "migrate"]);
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(written["rules"]["no-var"], "error", "{written}");
    assert!(written["globals"].get("a//b").is_some(), "{written}");
}

#[test]
fn a_black_target_older_than_ruff_knows_becomes_the_oldest_one_it_knows() {
    let repo = Repo::new(&[
        (
            "pyproject.toml",
            "[tool.black]\ntarget-version = [\"py36\", \"py37\", \"py38\"]\n",
        ),
        ("app.py", "total = 1\n"),
    ]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(
        out.contains("left out target-version py36: the oldest version ruff can target is py37"),
        "{out}"
    );
    let written = repo.read("pyproject.toml");
    assert!(written.contains("target-version = \"py37\""), "{written}");
    drop(repo.rasp(&["lint", "app.py"]));
}

#[test]
fn the_imports_that_isort_adds_stay_whole_statements() {
    let repo = Repo::new(&[
        (
            "setup.cfg",
            "[isort]\nprofile = black\nadd_imports = from __future__ import annotations, import os\n",
        ),
        (
            "app.py",
            "from __future__ import annotations\n\nimport os\n\nprint(os.name)\n",
        ),
    ]);
    drop(repo.rasp(&["config", "migrate"]));
    let written = repo.read("ruff.toml");
    assert!(
        written
            .contains("required-imports = [\"from __future__ import annotations\", \"import os\"]"),
        "{written}"
    );
    drop(repo.rasp(&["lint", "app.py"]));
}

#[test]
fn the_import_order_is_still_checked_after_flake8_chose_the_rules() {
    let repo = Repo::new(&[
        (
            "setup.cfg",
            "[flake8]\nmax-line-length = 88\n\n[isort]\nprofile = black\n",
        ),
        (
            "app.py",
            "import sys\nimport os\n\nprint(os.name, sys.path)\n",
        ),
    ]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(
        out.contains("imported lint.extend-select = [\"I\"]"),
        "{out}"
    );
    let (code, out) = repo.rasp_with(&["lint", "app.py"], None);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("I001"), "{out}");
}

#[test]
fn defaults_of_isort_that_ruff_does_not_share_are_named() {
    let repo = Repo::new(&[("setup.cfg", "[isort]\nknown_first_party = shop\n")]);
    let out = repo.rasp(&["config", "migrate"]);
    for left in [
        "multi-line-output = 0 (isort's default): ruff wraps imports only in Black's style",
        "line-length = 79 (isort's default): ruff wraps imports at line-length, which is 88",
    ] {
        assert!(out.contains(&format!("left out {left}")), "{out}");
    }
}

#[test]
fn a_flake8_config_without_a_width_keeps_the_default_width_of_flake8() {
    let long = format!("total = \"{}\"\n", "a".repeat(72));
    let repo = Repo::new(&[
        (".flake8", "[flake8]\nexclude = build\n"),
        ("app.py", &long),
    ]);
    drop(repo.rasp(&["config", "migrate"]));
    let (code, out) = repo.rasp_with(&["lint", "app.py"], None);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("E501"), "{out}");
}

#[test]
fn per_file_ignores_reach_every_file_that_they_name() {
    let unused = "import os\n";
    let repo = Repo::new(&[
        (
            ".flake8",
            "[flake8]\nmax-line-length = 88\nper-file-ignores =\n    a.py,b.py: F401\n    c.py : F401\n",
        ),
        ("a.py", unused),
        ("b.py", unused),
        ("c.py", unused),
    ]);
    drop(repo.rasp(&["config", "migrate"]));
    let written = repo.read("ruff.toml");
    for line in [
        "\"a.py\" = [\"F401\"]",
        "\"b.py\" = [\"F401\"]",
        "\"c.py\" = [\"F401\"]",
    ] {
        assert!(written.contains(line), "{line} is missing:\n{written}");
    }
    drop(repo.rasp(&["lint", "a.py", "b.py", "c.py"]));
}

#[test]
fn complexity_stays_off_when_flake8_does_not_measure_it() {
    let branches = "    if value:\n        value -= 1\n".repeat(14);
    let app = format!("def count(value):\n{branches}    return value\n");
    for settings in ["max-complexity = -1", "select = C,E,F,W"] {
        let config = format!("[flake8]\nmax-line-length = 88\n{settings}\n");
        let repo = Repo::new(&[(".flake8", &config), ("app.py", &app)]);
        drop(repo.rasp(&["config", "migrate"]));
        drop(repo.rasp(&["lint", "app.py"]));
    }
}

#[test]
fn settings_of_flake8_plugins_turn_on_the_rules_that_read_them() {
    let repo = Repo::new(&[
        (
            ".flake8",
            "[flake8]\nmax-line-length = 88\ndocstring-convention = google\ninline-quotes = single\n",
        ),
        ("app.py", "NAME = \"shop\"\n"),
    ]);
    drop(repo.rasp(&["config", "migrate"]));
    let (code, out) = repo.rasp_with(&["lint", "app.py"], None);
    assert_eq!(code, 1, "{out}");
    for rule in ["D100", "Q000"] {
        assert!(out.contains(rule), "{rule} is missing:\n{out}");
    }
}

#[test]
fn the_flake8_table_of_pyproject_toml_is_read() {
    let repo = Repo::new(&[(
        "pyproject.toml",
        "[tool.flake8]\nmax-line-length = 100\nextend-ignore = [\"E203\"]\nper-file-ignores = [\"__init__.py:F401\", \"tests/*:F811\"]\n",
    )]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(
        out.contains("removed [tool.flake8] from pyproject.toml"),
        "{out}"
    );
    let written = repo.read("pyproject.toml");
    for line in [
        "line-length = 100",
        "ignore = [\"E203\"]",
        "\"__init__.py\" = [\"F401\"]",
        "\"tests/*\" = [\"F811\"]",
    ] {
        assert!(written.contains(line), "{line} is missing:\n{written}");
    }
    assert!(!written.contains("flake8"), "{written}");
}

#[test]
fn the_flake8_rule_that_ruff_does_not_have_is_named() {
    let repo = Repo::new(&[(".flake8", "[flake8]\nmax-line-length = 88\n")]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(
        out.contains("left out default select F: ruff does not have F824"),
        "{out}"
    );
}

#[test]
fn an_array_that_ruff_already_has_keeps_its_comments_and_layout() {
    let repo = Repo::new(&[(
        "pyproject.toml",
        "[tool.black]\nextend-exclude = \"generated\"\n\n[tool.ruff]\nextend-exclude = [\n    # made by protoc\n    \"proto\",\n    \"build\", # output\n]\n",
    )]);
    drop(repo.rasp(&["config", "migrate"]));
    let written = repo.read("pyproject.toml");
    for part in [
        "    # made by protoc\n    \"proto\",\n",
        "    \"build\"",
        "# output",
        "    \"*generated*\"",
    ] {
        assert!(written.contains(part), "{part} is missing:\n{written}");
    }
}

#[test]
fn configs_below_the_top_folder_are_named() {
    let repo = Repo::new(&[
        (".flake8", "[flake8]\nmax-line-length = 88\n"),
        (
            "backend/setup.cfg",
            "[metadata]\nname = shop\n\n[flake8]\nmax-line-length = 100\n",
        ),
        ("docs/setup.cfg", "[metadata]\nname = docs\n"),
        ("web/.eslintrc.json", "{}\n"),
    ]);
    for args in [
        &["config", "migrate", "--dry-run"][..],
        &["config", "migrate"],
    ] {
        let out = repo.rasp(args);
        assert!(
            out.contains("not read backend/setup.cfg, web/.eslintrc.json: only the configs in the top folder of the repository are imported"),
            "{out}"
        );
    }
    let only = Repo::new(&[("web/.flake8", "[flake8]\n")]);
    let out = only.rasp(&["config", "migrate"]);
    assert!(out.contains("not read web/.flake8: only"), "{out}");
}

#[test]
fn package_json_keeps_its_layout_and_its_numbers() {
    let repo = Repo::new(&[(
        "package.json",
        "{\n\t\"name\": \"shop\",\n\t\"eslintConfig\": { \"rules\": { \"no-debugger\": \"error\" } },\n\t\"build\": 12345678901234567890123,\n\t\"files\": [\"a\", \"b\"]\n}\n",
    )]);
    drop(repo.rasp(&["config", "migrate", "--remove-sources"]));
    assert_eq!(
        repo.read("package.json"),
        "{\n\t\"name\": \"shop\",\n\t\"build\": 12345678901234567890123,\n\t\"files\": [\"a\", \"b\"]\n}\n"
    );
}

#[test]
fn a_typescript_rule_that_replaces_a_rule_of_eslint_stays_on() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            r#"{ "plugins": ["@typescript-eslint"], "rules": { "no-unused-vars": "off", "@typescript-eslint/no-unused-vars": ["error", { "args": "none" }], "@typescript-eslint/no-redeclare": "error", "no-redeclare": "off" } }"#,
        ),
        ("src/app.ts", "const total = 1;\nexport {};\n"),
    ]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(!out.contains("not imported rule"), "{out}");
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(
        written["rules"],
        serde_json::json!({ "no-unused-vars": ["error", { "args": "none" }], "no-redeclare": "error" })
    );
    let (code, out) = repo.rasp_with(&["lint", "src"], None);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no-unused-vars"), "{out}");
}

#[test]
fn options_that_oxlint_cannot_read_do_not_break_the_config() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            r#"{ "rules": { "no-debugger": ["error", { "loud": true }], "no-var": "error", "eqeqeq": ["error", "never"] } }"#,
        ),
        ("src/app.js", "debugger;\n"),
    ]);
    let out = repo.rasp(&["config", "migrate"]);
    for rule in ["no-debugger", "eqeqeq"] {
        assert!(
            out.contains(&format!("not imported options of rule {rule}: oxlint")),
            "{out}"
        );
    }
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(
        written["rules"],
        serde_json::json!({ "no-debugger": "error", "no-var": "error", "eqeqeq": "error" })
    );
    let (code, out) = repo.rasp_with(&["lint", "src"], None);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no-debugger"), "{out}");
}

#[test]
fn the_rules_of_eslint_recommended_are_written_out() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            r#"{ "extends": "eslint:recommended", "env": { "node": true }, "rules": { "no-empty": "off" } }"#,
        ),
        (
            "src/app.js",
            "const escape = require(\"escape\");\ntry {\n  escape(\"a\\-b\");\n} catch (error) {}\n",
        ),
    ]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(
        out.contains("imported eslint:recommended as 55 rules"),
        "{out}"
    );
    for left in [
        "no-dupe-args, no-extra-semi, no-mixed-spaces-and-tabs, no-new-symbol, no-octal of eslint:recommended: oxlint does not have them",
        "no-undef of eslint:recommended: oxlint's version is not finished",
    ] {
        assert!(out.contains(&format!("left out {left}")), "{out}");
    }
    let (code, out) = repo.rasp_with(&["lint", "src/app.js"], None);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("no-useless-escape") && out.contains("1 error"),
        "{out}"
    );
    for rule in ["no-empty", "no-redeclare"] {
        assert!(!out.contains(rule), "{rule}:\n{out}");
    }
}

#[test]
fn an_eslintrc_in_yaml_with_comments_of_json_is_read() {
    let repo = Repo::new(&[(
        ".eslintrc",
        "{\n    /* the shop */\n    \"globals\": { \"shop//main\": true },\n    rules: {\n        no-debugger: 2,\n        // no-empty: 2, not yet\n        eqeqeq: [2, \"always\"]\n    }\n}\n",
    )]);
    drop(repo.rasp(&["config", "migrate"]));
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(
        written,
        serde_json::json!({
            "globals": { "shop//main": "writable" },
            "rules": { "no-debugger": "error", "eqeqeq": ["error", "always"] }
        })
    );
}

#[test]
fn a_javascript_eslintrc_says_the_whole_command_that_converts_it() {
    let repo = Repo::new(&[(".eslintrc.cjs", "module.exports = {};\n")]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(
        out.contains("convert it with `npx @eslint/migrate-config .eslintrc.cjs`, install the packages it names and rerun"),
        "{out}"
    );
}

#[test]
fn deleting_the_old_configs_is_offered_only_when_one_can_go() {
    let hint = "rerun with --remove-sources";
    let partly = Repo::new(&[(
        ".eslintrc.json",
        r#"{ "rules": { "no-debugger": "error", "indent": "error" } }"#,
    )]);
    let out = partly.rasp(&["config", "migrate"]);
    assert!(!out.contains(hint), "{out}");
    let whole = Repo::new(&[(".eslintrc.json", r#"{ "rules": { "no-debugger": 2 } }"#)]);
    let out = whole.rasp(&["config", "migrate"]);
    assert!(out.contains(hint), "{out}");
}

#[test]
fn the_lint_rules_of_biome_are_named_as_not_imported() {
    for (config, is_named) in [
        ("{ \"linter\": { \"rules\": {} } }\n", true),
        ("{ // off\n  \"linter\": { \"enabled\": false } }\n", false),
    ] {
        let repo = Repo::new(&[("biome.jsonc", config)]);
        let out = repo.rasp(&["config", "migrate"]);
        assert_eq!(
            out.contains(
                "not imported the lint rules of biome.jsonc: rasp reads only its formatter settings"
            ),
            is_named,
            "{out}"
        );
    }
}

#[test]
fn defaults_that_eslint_and_oxlint_do_not_share_are_written_out() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            r#"{ "rules": { "eqeqeq": ["error", "allow-null"], "no-unused-vars": ["error", { "args": "none" }] } }"#,
        ),
        (
            "src/app.js",
            "export function load(value) {\n  try {\n    return value == null;\n  } catch (error) {\n    return true;\n  }\n}\n",
        ),
    ]);
    drop(repo.rasp(&["config", "migrate"]));
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(
        written["rules"],
        serde_json::json!({
            "eqeqeq": ["error", "always", { "null": "ignore" }],
            "no-unused-vars": ["error", { "args": "none", "caughtErrors": "none" }]
        })
    );
    drop(repo.rasp(&["lint", "src"]));
}

#[test]
fn the_codes_of_a_project_for_the_terminal_are_shown_and_not_sent() {
    let red = "\u{1b}[31m";
    let flake8 = format!(
        "[flake8]\nmax-line-length = 88\nshop{red} = 1\nselect = E,{red}X\nper-file-ignores =\n    {red}a.py: X1\n"
    );
    let eslint = r#"{ "extends": ["\u001b[31mshop"], "plugins": ["\u001b[31mshop"], "rules": { "\u001b[31mshop": 2, "no-var": 2 } }"#;
    let repo = Repo::new(&[
        (".flake8", &flake8),
        (".eslintrc.json", eslint),
        ("README.md", "shop\n"),
    ]);
    for args in [
        &["config", "migrate", "--dry-run"][..],
        &["config", "migrate"],
    ] {
        let out = repo.rasp(args);
        assert!(out.contains("not imported"), "{out}");
        assert!(out.contains("\\x1B[31m"), "{out}");
        assert!(!out.contains('\u{1b}'), "{out:?}");
    }
}

#[cfg(unix)]
#[test]
fn the_name_of_an_unread_config_sends_no_code_to_the_terminal() {
    let red = "\u{1b}[31mweb/.flake8";
    let repo = Repo::new(&[(red, "[flake8]\n")]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(out.contains("not read \\x1B[31mweb/.flake8"), "{out:?}");
}

#[test]
fn a_comment_of_an_eslintrc_does_not_end_with_its_own_star() {
    let text = "{\n  /*/ all of them */\n  rules: { \"no-var\": error }\n}\n";
    let repo = Repo::new(&[(".eslintrc", text)]);
    drop(repo.rasp(&["config", "migrate"]));
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(written["rules"]["no-var"], "error", "{written}");
}

#[test]
fn a_black_exclude_of_a_part_of_a_name_still_leaves_the_files_out() {
    for (regex, file, other) in [
        (r"_pb2\.py$", "shop_pb2.py", "shop.py"),
        ("gen_", "app/gen_shop/cart.py", "app/shop/cart.py"),
        (r"\.pyi$", "shop.pyi", "shop.py"),
        (r"/build/|_pb2\.py$", "app/shop_pb2.py", "app/shop.py"),
        ("generated", "app/shop_generated.py", "app/shop.py"),
        (
            "/made/generated/",
            "app/made/generated/a.py",
            "app/made/a.py",
        ),
        ("pb2.py", "x_pb2.py", "x.py"),
        ("data/cases", "tests/data/cases/a.py", "tests/data/a.py"),
    ] {
        for key in ["extend-exclude", "exclude"] {
            let config = format!("[tool.black]\n{key} = '{regex}'\n");
            let text = "x  = 'generated'\n";
            let repo = Repo::new(&[("pyproject.toml", &config), (file, text), (other, text)]);
            let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
            assert!(out.contains("removed [tool.black]"), "{regex}: {out}");
            drop(repo.rasp(&["fmt"]));
            assert_eq!(repo.read(file), text, "{key} = {regex}: {out}");
            assert_eq!(repo.read(other), "x = \"generated\"\n", "{regex}: {out}");
        }
    }
    let config = "[tool.black]\nextend-exclude = 'gen_[0-9]'\n";
    let repo = Repo::new(&[("pyproject.toml", config)]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    let kept = "kept [tool.black] in pyproject.toml: 1 setting not imported";
    assert!(out.contains(kept), "{out}");
    assert!(repo.read("pyproject.toml").starts_with(config), "{out}");
}

#[test]
fn an_eslintrc_stays_while_an_extended_glob_of_its_overrides_is_not_imported() {
    for (key, glob) in [
        ("files", "**/!(shop).js"),
        ("files", "**/?(*.)+(spec|test).js"),
        ("files", "src/*(a|b).js"),
        ("files", "@(src|lib/web)/*.js"),
        ("excludedFiles", "+(a|b).js"),
    ] {
        let files = if key == "files" {
            ""
        } else {
            r#""files": "*.js", "#
        };
        let config = format!(
            r#"{{ "rules": {{ "no-eval": "error" }}, "overrides": [{{ {files}"{key}": "{glob}", "rules": {{ "no-var": "error" }} }}] }}"#
        );
        let repo = Repo::new(&[(".eslintrc.json", &config)]);
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        for part in [
            format!("not imported overrides[0] {key} {glob}: "),
            "kept .eslintrc.json: 1 setting not imported".to_owned(),
        ] {
            assert!(out.contains(&part), "{part}: {out}");
        }
        assert_eq!(repo.read(".eslintrc.json"), config, "{out}");
        let written: serde_json::Value =
            serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
        assert_eq!(written["overrides"], serde_json::json!([]), "{out}");
    }
}

#[test]
fn an_extended_glob_with_a_plain_twin_is_imported() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            r#"{ "overrides": [{ "files": ["**/?(*.)test.ts?(x)", "@(cart|shop).js"], "excludedFiles": "app/(web)/*.js", "rules": { "no-var": "error" } }] }"#,
        ),
        ("src/cart.js", "var a = 1;\nexport { a };\n"),
        ("src/a.test.tsx", "var a = 1;\nexport { a };\n"),
        ("src/test.ts", "var a = 1;\nexport { a };\n"),
        ("src/other.js", "var a = 1;\nexport { a };\n"),
        ("app/(web)/shop.js", "var a = 1;\nexport { a };\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(out.contains("removed .eslintrc.json"), "{out}");
    let written: serde_json::Value = serde_json::from_str(&repo.read(".oxlintrc.json")).unwrap();
    assert_eq!(
        written["overrides"][0]["files"],
        serde_json::json!([
            "**/test.ts",
            "**/test.tsx",
            "**/*.test.ts",
            "**/*.test.tsx",
            "cart.js",
            "shop.js"
        ])
    );
    for (file, code) in [
        ("src/cart.js", 1),
        ("src/a.test.tsx", 1),
        ("src/test.ts", 1),
        ("src/other.js", 0),
        ("app/(web)/shop.js", 0),
    ] {
        let (found, out) = repo.rasp_with(&["lint", file], None);
        assert_eq!(found, code, "{file}: {out}");
        assert_eq!(out.contains("no-var"), code == 1, "{file}: {out}");
    }
}

#[test]
fn the_comment_above_the_next_ini_section_stays() {
    for file in ["setup.cfg", "tox.ini"] {
        let repo = Repo::new(&[(
            file,
            "[metadata]\nname = shop\n\n[flake8]\nmax-line-length = 100\n\n# Ask Mia before a change.\n\n; And Tom.\n[options]\npackages = find:\n",
        )]);
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        assert!(
            out.contains(&format!("removed [flake8] from {file}")),
            "{out}"
        );
        assert_eq!(
            repo.read(file),
            "[metadata]\nname = shop\n\n# Ask Mia before a change.\n\n; And Tom.\n[options]\npackages = find:\n"
        );
    }
}

#[test]
fn an_eslintrc_stays_while_something_in_it_is_still_needed() {
    let plain = r#"{ "rules": { "no-var": "error" } }"#;
    let options = r#"{ "rules": { "no-console": ["error", { "allow": ["warn"] }] }, "overrides": [{ "files": "scripts/**", "rules": { "no-console": "warn" } }] }"#;
    let off = r#"{ "rules": { "no-console": ["error", { "allow": ["warn"] }] }, "overrides": [{ "files": "scripts/**", "rules": { "no-console": "off" } }] }"#;
    let ignores = (
        "package.json",
        r#"{ "name": "shop", "eslintIgnore": ["made.js"] }"#,
    );
    let below = (
        "packages/a/.eslintrc.json",
        r#"{ "extends": "../../.eslintrc.json" }"#,
    );
    let apart = ("packages/a/.eslintrc.json", r#"{ "extends": "../b.json" }"#);
    for (config, more, said) in [
        (plain, None, "removed .eslintrc.json"),
        (off, None, "removed .eslintrc.json"),
        (plain, Some(apart), "removed .eslintrc.json"),
        (
            options,
            None,
            "not imported options of overrides[0] rule no-console: ",
        ),
        (
            plain,
            Some(ignores),
            "not imported eslintIgnore in package.json: ",
        ),
        (
            plain,
            Some(below),
            "kept .eslintrc.json: packages/a/.eslintrc.json extends it",
        ),
    ] {
        let files: Vec<_> = [(".eslintrc.json", config)]
            .into_iter()
            .chain(more)
            .collect();
        let repo = Repo::new(&files);
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        assert!(out.contains(said), "{said}: {out}");
        let is_there = repo.root.join(".eslintrc.json").exists();
        assert_eq!(is_there, !said.starts_with("removed"), "{out}");
    }
}

#[test]
fn a_header_with_a_comment_ends_the_section_that_is_deleted() {
    for end in ["\n", "\r\n"] {
        let text = "[flake8]\nmax-line-length = 99\n\n# types\n\n[mypy]  # strict\nstrict = True\n"
            .replace('\n', end);
        let repo = Repo::new(&[("setup.cfg", &text)]);
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        let kept = "# types\n\n[mypy]  # strict\nstrict = True\n".replace('\n', end);
        assert_eq!(repo.read("setup.cfg"), kept, "{out}");
    }
}

#[test]
fn a_second_run_keeps_the_width_that_the_first_one_wrote() {
    let repo = Repo::new(&[
        (
            "pyproject.toml",
            "[tool.black]\npreview = false\ntarget-version = [\"py311\"]\n",
        ),
        (
            ".flake8",
            "[flake8]\nmax-line-length = 160\nselect = E501\nmade-up = 1\n",
        ),
    ]);
    drop(repo.rasp(&["config", "migrate", "--remove-sources"]));
    let first = repo.read("pyproject.toml");
    assert!(first.contains("max-line-length = 160"), "{first}");
    drop(repo.rasp(&["config", "migrate", "--remove-sources"]));
    assert_eq!(repo.read("pyproject.toml"), first);
}

#[test]
fn a_config_of_flake8_that_flake8_never_read_is_named_and_kept() {
    let repo = Repo::new(&[
        ("setup.cfg", "[flake8]\nmax-line-length = 99\n"),
        ("tox.ini", "[flake8]\nmax-line-length = 120\n"),
    ]);
    for _ in 0..2 {
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        assert!(out.contains("not imported [flake8] in tox.ini: "), "{out}");
        assert!(repo.read("tox.ini").contains("120"), "{out}");
        assert!(!repo.read("ruff.toml").contains("120"), "{out}");
    }
}

#[test]
fn a_config_of_isort_that_isort_never_read_is_named_and_kept() {
    let repo = Repo::new(&[
        (
            ".isort.cfg",
            "[settings]\nprofile = black\nknown_first_party = shop\n",
        ),
        (
            "pyproject.toml",
            "[tool.isort]\nknown_first_party = [\"old\"]\nforce_single_line = true\n",
        ),
        ("setup.cfg", "[settings]\nname = shop\n"),
    ]);
    for _ in 0..2 {
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        assert!(
            out.contains("not imported [tool.isort] in pyproject.toml: "),
            "{out}"
        );
        assert!(
            out.contains("kept .isort.cfg: 1 setting not imported"),
            "{out}"
        );
        let config = repo.read("pyproject.toml");
        assert!(
            config.contains("known-first-party = [\"shop\"]"),
            "{config}"
        );
        assert!(!config.contains("force-single-line"), "{config}");
    }
}

#[test]
fn a_folder_that_black_leaves_out_at_the_top_stays_at_the_top() {
    for (regex, out_of_it) in [
        ("^/docs/", "docs/a.py"),
        ("^/gen_", "gen_a/b.py"),
        ("/build/|^/docs/", "docs/a.py"),
        ("^/docs/|/build/", "docs/a.py"),
        ("^/(docs|site)/", "site/a.py"),
    ] {
        let text = "import os\na = {  }\n";
        let deeper = format!("src/{out_of_it}");
        let config = format!("[tool.black]\nexclude = '{regex}'\n");
        let repo = Repo::new(&[
            ("pyproject.toml", &config),
            (out_of_it, text),
            (&deeper, text),
        ]);
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        assert!(out.contains("removed [tool.black]"), "{out}");
        let (_, found) = repo.rasp_with(&["lint"], None);
        assert!(
            !found.contains(&format!(" {out_of_it}")),
            "{regex}: {found}"
        );
        assert!(found.contains(&deeper), "{regex}: {found}");
        drop(repo.rasp(&["fmt"]));
        assert_eq!(repo.read(out_of_it), text, "{out}");
        assert_eq!(repo.read(&deeper), "import os\n\na = {}\n", "{out}");
    }
}

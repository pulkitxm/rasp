use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(unix)]
#[path = "support/signals.rs"]
mod signals;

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

    fn javascript(&self) -> serde_json::Value {
        assert!(!self.exists(".oxlintrc.json"));
        let mut config: serde_json::Value = toml::from_str(&self.read("rasp.toml")).unwrap();
        config["lint"]["javascript"].take()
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
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[tool.ruff]\nline-length = 100\n\n[tool.ruff.format]\nquote-style = \"preserve\"\nexclude = [\"**/.venv/**\", \"**/generated/**\"]\n\n[tool.ruff.lint]\nselect = [\"E\", \"F\", \"W\"]\nignore = [\"E203\"]\nextend-select = [\"I\"]\n\n[tool.ruff.lint.isort]\nknown-first-party = [\"shop\"]\n"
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
fn eslintrc_rules_plugins_and_overrides_move_into_rasp_toml() {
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
    assert!(
        out.contains("`rasp lint` finds the same with [lint.javascript] as with the rules read from the ESLint config: 0 findings; run ESLint once more to compare"),
        "{out}"
    );
    assert!(!out.contains("before and after [lint.javascript]"), "{out}");
    let mut written = repo.javascript();
    let rules = written["rules"].as_object_mut().unwrap();
    assert_eq!(rules.len(), 57, "{rules:?}");
    rules.retain(|name, _| name.contains('/') || name == "no-debugger");
    assert_eq!(
        written,
        serde_json::json!({
            "plugins": ["typescript", "unicorn", "oxc", "react"],
            "env": { "browser": true },
            "exclude": ["dist/"],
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
    let written = repo.javascript();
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
    let written = repo.javascript();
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
    let written = repo.javascript();
    assert_eq!(written["settings"]["react"]["version"], "18.2");
}

#[test]
fn a_fully_imported_package_json_config_is_removed_from_package_json() {
    let repo = Repo::new(&[(
        "package.json",
        "{\n  \"name\": \"shop\",\n  \"eslintConfig\": {\n    \"rules\": { \"no-debugger\": \"error\" }\n  },\n  \"private\": true\n}\n",
    )]);
    let preview = repo.rasp(&["config", "migrate", "--dry-run", "--remove-sources"]);
    assert!(preview.contains("+++ b/rasp.toml"), "{preview}");
    assert!(preview.contains("-  \"eslintConfig\": {"), "{preview}");
    assert!(!repo.exists("rasp.toml"), "a dry run writes nothing");
    assert!(!preview.contains(".oxlintrc.json"), "{preview}");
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
        repo.read("rasp.toml"),
        "[lint.javascript.rules]\nno-debugger = \"error\"\n"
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
fn options_of_a_flat_config_that_oxlint_cannot_read_are_named_and_left_out() {
    use std::os::unix::fs::PermissionsExt as _;
    let repo = Repo::new(&[
        ("eslint.config.js", "export default [];\n"),
        ("a.js", "debugger;\n"),
    ]);
    let bin = repo.root.parent().unwrap().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let npx = bin.join("npx");
    std::fs::write(
        &npx,
        r#"#!/bin/sh
while [ "$1" != --output-file ]; do shift; done
cat > "$2" <<'END'
{
  "plugins": ["react"],
  "categories": { "correctness": "off" },
  "settings": { "react": { "version": "detect" } },
  "rules": {
    "no-debugger": "error",
    "react/no-unescaped-entities": ["error", { "forbid": [] }]
  },
  "overrides": [
    { "files": ["*.jsx"], "rules": { "react/jsx-no-undef": ["warn", { "allowGlobals": true }] } }
  ]
}
END
"#,
    )
    .unwrap();
    std::fs::set_permissions(&npx, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let (code, out) = repo.rasp_with(&["config", "migrate"], Some(Path::new(&path)));
    assert_eq!(code, 0, "{out}");
    for said in [
        "not imported options of rule react/no-unescaped-entities: ",
        "not imported options of overrides[0] rule react/jsx-no-undef: ",
        "left out settings react.version: ",
    ] {
        assert!(out.contains(said), "{said}\n{out}");
    }
    let (code, out) = repo.rasp_with(&["lint"], None);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no-debugger"), "{out}");
}

#[cfg(unix)]
#[test]
fn files_that_one_part_of_a_flat_config_ignores_are_still_checked_by_the_others() {
    use std::os::unix::fs::PermissionsExt as _;
    let repo = Repo::new(&[
        (
            "eslint.config.mjs",
            "export default [\n  { ignores: [\"dist/\"] },\n  { rules: { \"no-debugger\": \"error\" } },\n  [{ ignores: [\"**/*.js\", \"b.ts\"], rules: { eqeqeq: \"error\" } }],\n  { files: [\"*.ts\"], ignores: [\"c.ts\"], rules: { \"no-var\": \"error\" } },\n  { files: [[\"*.ts\", \"d/**\"]], ignores: [\"e.ts\"], rules: { \"no-eval\": \"error\" } },\n  { name: \"tea\", ignores: [() => false], rules: { \"no-empty\": \"error\" } },\n  { ignores: [() => false] },\n];\n",
        ),
        ("a.js", "debugger;\nif (a == 1) f();\n"),
        ("b.ts", "if (a == 1) f();\nvar b = 1;\n"),
        ("c.ts", "if (a == 1) f();\nvar c = 1;\n"),
        ("d/b.ts", "if (a == 1) f();\nvar d = 1;\n"),
        ("d/dist/a.js", "debugger;\n"),
        ("dist/a.js", "debugger;\n"),
    ]);
    let bin = repo.root.parent().unwrap().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(
        bin.join("tool.mjs"),
        r#"import { writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
const [output, config] = [process.argv.at(-2), process.argv.at(-1)];
const entries = (await import(pathToFileURL(config).href)).default;
const made = { categories: { correctness: "off" }, ignorePatterns: [], rules: {}, overrides: [] };
for (const { files, ignores = [], rules = {} } of entries) {
  if (files) made.overrides.push({ files, rules });
  else Object.assign(made.rules, rules) && made.ignorePatterns.push(...ignores);
}
writeFileSync(output, JSON.stringify(made));
"#,
    )
    .unwrap();
    let npx = bin.join("npx");
    std::fs::write(
        &npx,
        "#!/bin/sh\nexec node \"$(dirname \"$0\")/tool.mjs\" \"$@\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&npx, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let (code, out) = repo.rasp_with(&["config", "migrate"], Some(Path::new(&path)));
    assert_eq!(code, 0, "{out}");
    for said in [
        "not imported files [\"*.ts\",\"d/**\"] of entry 5: oxlint has no pattern for",
        "not imported a function in ignores of the entry \"tea\": only Node can ask a function",
        "not imported a function in ignores of entry 7: only Node can ask a function",
    ] {
        assert!(out.contains(said), "{said}\n{out}");
    }
    let (_, out) = repo.rasp_with(&["lint", "--format", "json"], None);
    let report: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    let mut found: Vec<String> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let rule = row["rule"].as_str().unwrap().rsplit('/').next().unwrap();
            format!("{} {rule}", row["path"].as_str().unwrap())
        })
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            "a.js no-debugger",
            "b.ts no-var",
            "c.ts eqeqeq",
            "d/b.ts eqeqeq",
            "d/dist/a.js no-debugger",
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_flat_config_whose_imports_are_missing_says_to_install_them() {
    use std::os::unix::fs::PermissionsExt as _;
    let repo = Repo::new(&[
        (
            "eslint.config.js",
            "import js from \"@eslint/js\";\nexport default [js.configs.recommended];\n",
        ),
        ("typos.toml", "[default.extend-words]\nteh = \"teh\"\n"),
    ]);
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
    assert!(
        repo.read("rasp.toml").contains("words = [\"teh\"]"),
        "{out}"
    );
}

#[test]
fn configs_that_are_not_imported_are_named() {
    let repo = Repo::new(&[
        (".markdownlint.json", "{ \"MD013\": false }\n"),
        (".markdownlintignore", "docs\n"),
        (".stylelintrc.json", "{}\n"),
        ("cspell.json", "{}\n"),
        ("shop/biome.json", "{ \"root\": false }\n"),
    ]);
    let out = repo.rasp(&["config", "migrate"]);
    for said in [
        "not read shop/biome.json: only the configs in the top folder",
        "not read cspell.json: rasp does not import the settings of cspell, so keep it for as long as you run cspell",
        "not read .markdownlint.json, .markdownlintignore: rasp does not import the settings of markdownlint",
        "not read .stylelintrc.json: rasp does not import the settings of Stylelint",
    ] {
        assert!(out.contains(said), "{said}\n{out}");
    }
}

#[test]
fn a_repo_without_old_configs_has_nothing_to_migrate() {
    let repo = Repo::new(&[("README.md", "# shop\n")]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(
        out.starts_with("Found no knip, depcheck, typos, actionlint, oxlint, ESLint, Biome, Prettier, swift-format, Black, isort or Flake8 config to migrate in "),
        "{out}"
    );
    assert_eq!(out.lines().count(), 1, "{out}");
}

#[test]
fn an_eslintrc_with_comments_and_plain_values_is_read_as_eslint_reads_it() {
    let text = "// the rules\n{\n  /* all of them */\n  rules: {\n    \"no-var\": error, // \"always\"\n    \"no-script-url\": [\"error\"],\n  },\n  globals: { \"a//b\": true }\n}\n";
    let repo = Repo::new(&[(".eslintrc", text)]);
    let _out = repo.rasp(&["config", "migrate"]);
    let written = repo.javascript();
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
fn a_second_move_leaves_the_width_of_the_formatter_alone() {
    let repo = Repo::new(&[
        ("pyproject.toml", "[tool.black]\nexclude = \"build\"\n"),
        (
            ".flake8",
            "[flake8]\nmax-line-length = 160\nselect = E,F,T4\n",
        ),
        ("app.py", "print(1)\n"),
    ]);
    let move_it = ["config", "migrate", "--remove-sources"];
    let out = repo.rasp(&move_it);
    assert!(out.contains("kept .flake8"), "{out}");
    let first = repo.read("pyproject.toml");
    assert!(first.contains("max-line-length = 160"), "{first}");
    drop(repo.rasp(&move_it));
    assert_eq!(repo.read("pyproject.toml"), first);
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
fn a_width_of_flake8_that_no_rule_measures_leaves_the_formatter_alone() {
    let repo = Repo::new(&[(
        ".flake8",
        "[flake8]\nmax-line-length = 80\nignore = E203, E501, W503\n",
    )]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(
        out.contains("left out max-line-length = 80: E501 is off, so no rule measures the lines"),
        "{out}"
    );
    assert!(!repo.read("ruff.toml").contains("line-length"), "{out}");
    let repo = Repo::new(&[(".flake8", "[flake8]\nmax-line-length = 80\n")]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(
        out.contains("the same width for `rasp fmt`, which wraps Python at 80 now and not at 88"),
        "{out}"
    );
    assert!(repo.read("ruff.toml").contains("line-length = 80"), "{out}");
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
        "    \"**/*generated*\"",
    ] {
        assert!(written.contains(part), "{part} is missing:\n{written}");
    }
}

#[test]
fn a_section_behind_the_moved_one_stays_when_its_header_has_a_remark() {
    let repo = Repo::new(&[
        ("a.py", "x = 1\n"),
        (
            "setup.cfg",
            "[flake8]  # style\nmax-line-length = 100\nper-file-ignores =\n    a.py: F401\n    [bc].py: E711\n\n# the package\n[metadata]  # names\nname = shop\n",
        ),
        ("web/tox.ini", "[flake8]  # style\nselect = E\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(out.contains("removed [flake8] from setup.cfg"), "{out}");
    assert!(out.contains("not read web/tox.ini: only"), "{out}");
    assert_eq!(
        repo.read("setup.cfg"),
        "# the package\n[metadata]  # names\nname = shop\n"
    );
    let ruff = repo.read("ruff.toml");
    for line in ["\"a.py\" = [\"F401\"]", "\"[bc].py\" = [\"E711\"]"] {
        assert!(ruff.contains(line), "{line} is missing:\n{ruff}");
    }
}

#[cfg(unix)]
#[test]
fn a_migration_that_cannot_remove_a_config_changes_nothing() {
    use std::os::unix::fs::PermissionsExt as _;

    let actions = "self-hosted-runner:\n  labels: [big]\n";
    let repo = Repo::new(&[
        ("rasp.toml", "preset = \"strict\"\n"),
        (".github/actionlint.yaml", actions),
        (
            ".github/workflows/ci.yml",
            "on: push\njobs:\n  a:\n    runs-on: big\n    steps:\n      - run: echo hi\n",
        ),
    ]);
    let folder = repo.root.join(".github");
    let allow = |mode| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(0o555);
    let is_root = std::fs::write(folder.join("new"), "").is_ok();
    let (code, out) = repo.rasp_with(&["config", "migrate", "--remove-sources"], None);
    allow(0o755);
    if is_root {
        return;
    }
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("cannot remove .github/actionlint.yaml"),
        "{out}"
    );
    assert_eq!(repo.read("rasp.toml"), "preset = \"strict\"\n");
    assert_eq!(repo.read(".github/actionlint.yaml"), actions);
}

#[cfg(unix)]
#[test]
fn a_migration_that_is_stopped_during_its_proof_changes_nothing() {
    let old = "semi: false\n";
    let script = "a(1);\n".repeat(2000);
    let names: Vec<String> = (0..60).map(|at| format!("{at}.js")).collect();
    let mut files = vec![(".prettierrc", old)];
    files.extend(names.iter().map(|name| (name.as_str(), script.as_str())));
    let was_stopped = (0..5).any(|_| {
        let repo = Repo::new(&files);
        let is_done = !stopped_when(&repo, || !repo.exists(".prettierrc"));
        assert_ne!(repo.exists(".prettierrc"), is_done);
        assert_eq!(repo.exists("rasp.toml"), is_done);
        !is_done
    });
    assert!(was_stopped, "every run was done before its signal came");
}

#[cfg(unix)]
fn stopped_when(repo: &Repo, is_time: impl Fn() -> bool) -> bool {
    let mut child = Command::new(RASP)
        .args(["config", "migrate", "--remove-sources"])
        .current_dir(&repo.root)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GIT_DIR")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    while !is_time() && child.try_wait().unwrap().is_none() {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let pid = rustix::process::Pid::from_child(&child);
    _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM).is_ok();
    !child.wait().unwrap().success()
}

#[cfg(unix)]
#[test]
fn a_linked_config_is_a_link_again_when_a_migration_is_undone() {
    let own = "# mine\r\npreset = \"strict\"\r\n";
    let script = "a(1);\nfunction f() {\n  b();\n}\n".repeat(1000);
    let names: Vec<String> = (0..60).map(|at| format!("{at}.js")).collect();
    let mut files = vec![("rasp.toml", own), ("shared/prettier", "semi: false\n")];
    files.extend(names.iter().map(|name| (name.as_str(), script.as_str())));
    let linked = |more: &[(&str, &str)]| {
        let repo = Repo::new(&[&files, more].concat());
        std::os::unix::fs::symlink("shared/prettier", repo.root.join(".prettierrc")).unwrap();
        repo
    };
    let is_as_before = |repo: &Repo| {
        let target = std::fs::read_link(repo.root.join(".prettierrc")).unwrap();
        assert_eq!(target.to_str(), Some("shared/prettier"));
        assert_eq!(repo.read("rasp.toml"), own);
    };

    let unproven = linked(&[(".prettierrc.json", "{\"tabWidth\": 4}\n")]);
    let out = unproven.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(out.contains("not imported .prettierrc"), "{out}");
    is_as_before(&unproven);

    let was_stopped = (0..5).any(|_| {
        let repo = linked(&[]);
        let is_stopped = stopped_when(&repo, || !repo.exists(".prettierrc"));
        if is_stopped {
            is_as_before(&repo);
        }
        is_stopped
    });
    assert!(was_stopped, "every run was done before its signal came");
}

#[cfg(unix)]
#[test]
fn a_migration_that_is_stopped_after_it_turned_rules_off_keeps_only_what_is_proven() {
    let biome = "{\"linter\": {\"rules\": {\"recommended\": false, \"performance\": {\"noImgElement\": \"error\"}}}}\n";
    let page = "export const A = () => <div><img src=\"a.png\" /><script src=\"https://x.y/z.js\"></script></div>;\n".to_owned()
        + &"a(1);\n".repeat(3000);
    let names: Vec<String> = (0..60).map(|at| format!("src/{at}.tsx")).collect();
    let mut files = vec![("biome.json", biome)];
    files.extend(names.iter().map(|name| (name.as_str(), page.as_str())));
    let was_stopped = (0..5).any(|_| {
        let repo = Repo::new(&files);
        let is_off = || {
            std::fs::read_to_string(repo.root.join("rasp.toml"))
                .is_ok_and(|text| text.contains("no-sync-scripts"))
        };
        let is_stopped = stopped_when(&repo, is_off);
        if is_stopped {
            assert_eq!(repo.read("rasp.toml"), "[fmt]\nstyle = \"biome\"\n");
            assert_eq!(repo.read("biome.json"), biome);
        }
        is_stopped
    });
    assert!(was_stopped, "every run was done before its signal came");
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
    let written = repo.javascript();
    assert_eq!(
        written["rules"],
        serde_json::json!({ "no-unused-vars": { "level": "error", "args": "none" }, "no-redeclare": "error" })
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
    let written = repo.javascript();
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
    let written = repo.javascript();
    assert_eq!(
        written,
        serde_json::json!({
            "globals": { "shop//main": "writable" },
            "rules": { "no-debugger": "error", "eqeqeq": { "level": "error", "options": ["always"] } }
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
fn a_config_that_stays_as_it_is_does_not_count_as_migrated() {
    let repo = Repo::new(&[
        (".eslintrc.js", "module.exports = {};\n"),
        (".prettierrc", "{ \"semi\": false }\n"),
    ]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(out.contains(".eslintrc.js was not migrated\n"), "{out}");
    assert!(!out.contains(".eslintrc.js -> "), "{out}");
    assert!(out.contains("Migrated 1 of 2 configs"), "{out}");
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
    let written = repo.javascript();
    assert_eq!(
        written["rules"],
        serde_json::json!({
            "eqeqeq": { "level": "error", "options": ["always", { "null": "ignore" }] },
            "no-unused-vars": { "level": "error", "args": "none", "caughtErrors": "none" }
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
    let written = repo.javascript();
    assert_eq!(written["rules"]["no-var"], "error", "{written}");
}

#[test]
fn an_eslintrc_does_not_change_a_table_that_is_already_there() {
    let config = "[lint.javascript.rules]\nno-var = \"error\"\n";
    let old = r#"{ "rules": { "no-debugger": "error" } }"#;
    let repo = Repo::new(&[(".eslintrc.json", old), ("rasp.toml", config)]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(
        out.contains("not imported .eslintrc.json: rasp.toml already has a [lint.javascript] table with other settings"),
        "{out}"
    );
    assert_eq!(repo.read("rasp.toml"), config, "{out}");
    assert!(repo.exists(".eslintrc.json"), "{out}");
    assert!(!repo.exists(".oxlintrc.json"), "{out}");
    let same = r#"{ "rules": { "no-var": "error" } }"#;
    let repo = Repo::new(&[(".eslintrc.json", same), ("rasp.toml", config)]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert_eq!(repo.read("rasp.toml"), config, "{out}");
    assert!(!repo.exists(".eslintrc.json"), "{out}");
    assert!(!repo.exists(".oxlintrc.json"), "{out}");
}

#[test]
fn an_option_that_toml_cannot_hold_keeps_the_eslintrc() {
    let eslint = "{ \"rules\": { \"no-var\": \"error\", \"no-restricted-imports\": [\"error\", { \"paths\": [{ \"name\": \"lodash\", \"message\": null }] }] } }\n";
    let repo = Repo::new(&[(".eslintrc.json", eslint)]);
    for _ in 0..2 {
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        assert!(out.contains("TOML cannot say `null`"), "{out}");
        assert!(repo.exists(".eslintrc.json"), "{out}");
    }
}

#[test]
fn every_kind_of_config_below_the_top_folder_is_named() {
    for (name, text) in [
        ".prettierrc",
        "prettier.config.mjs",
        "biome.json",
        ".oxlintrc.json",
        ".swift-format",
        "typos.toml",
        "knip.json",
        "knip.ts",
        "oxlint.config.ts",
        ".depcheckrc",
    ]
    .map(|name| (name, "{}\n"))
    .into_iter()
    .chain([
        ("package.json", "{ \"prettier\": { \"semi\": false } }\n"),
        ("package.json", "{ \"eslintConfig\": {} }\n"),
        ("pyproject.toml", "[tool.typos.default]\nlocale = \"en\"\n"),
        ("Cargo.toml", "[package.metadata.typos.files]\n"),
    ]) {
        let path = format!("web/{name}");
        let repo = Repo::new(&[(&path, text)]);
        let out = repo.rasp(&["config", "migrate"]);
        assert!(out.contains(&format!("not read {path}: only")), "{out}");
    }
    let repo = Repo::new(&[("web/package.json", "{ \"name\": \"web\" }\n")]);
    assert!(!repo.rasp(&["config", "migrate"]).contains("not read"));
}

#[test]
fn windows_line_ends_stay_in_the_files_that_are_changed() {
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "# shop\r\npreset = \"strict\" # why\r\n\r\n[fmt]\r\nstrict = true\r\n",
        ),
        (".prettierrc", "{ \"singleQuote\": true }\n"),
        (
            "pyproject.toml",
            "[project]\r\nname = \"shop\"\r\n\r\n[tool.black]\r\nline-length = 90\r\n",
        ),
    ]);
    drop(repo.rasp(&["config", "migrate", "--remove-sources"]));
    for name in ["rasp.toml", "pyproject.toml"] {
        let text = repo.read(name);
        assert!(!text.replace("\r\n", "").contains('\n'), "{name}: {text:?}");
    }
    assert!(repo.read("rasp.toml").contains("# why\r\n"));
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
fn a_list_of_flake8_with_an_indented_bracket_stays() {
    let text = "[flake8]\nexclude =\n    [a-c]\n    build\nmax-line-length = 100\n";
    let repo = Repo::new(&[("setup.cfg", text)]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert_eq!(repo.read("setup.cfg"), text, "{out}");
}

#[test]
fn the_settings_of_another_tool_do_not_keep_a_config_of_isort() {
    let repo = Repo::new(&[
        ("pyproject.toml", "[tool.isort]\nprofile = \"black\"\n"),
        ("setup.cfg", "[settings]\ncolor = red\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(out.contains("removed [tool.isort]"), "{out}");
    assert_eq!(repo.read("setup.cfg"), "[settings]\ncolor = red\n", "{out}");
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

#[test]
fn black_leaves_out_one_folder_at_the_top_and_one_at_every_depth() {
    let repo = Repo::new(&[
        (
            "pyproject.toml",
            "[tool.black]\nexclude = '^/docs/|/made/'\n",
        ),
        ("docs/a.py", "a = {  }\n"),
        ("src/docs/a.py", "a = {  }\n"),
        ("src/made/a.py", "a = {  }\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    drop(repo.rasp(&["fmt"]));
    assert_eq!(repo.read("docs/a.py"), "a = {  }\n", "{out}");
    assert_eq!(repo.read("src/docs/a.py"), "a = {}\n", "{out}");
    assert_eq!(repo.read("src/made/a.py"), "a = {  }\n", "{out}");
}

#[test]
fn the_knip_key_of_package_json_goes_although_the_lines_below_it_move() {
    let repo = Repo::new(&[
        (
            "package.json",
            "{\n  \"name\": \"shop\",\n  \"main\": \"a.js\",\n  \"knip\": {\n    \"ignore\": [\"b.js\"]\n  },\n  \"dependencies\": {\n    \"left-pad\": \"1.0.0\"\n  }\n}\n",
        ),
        ("a.js", "console.log(1);\n"),
        ("b.js", "console.log(2);\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(!repo.read("package.json").contains("knip"), "{out}");
    assert!(repo.read("rasp.toml").contains("b.js"), "{out}");
}

#[test]
fn sorted_imports_that_biome_had_off_stay_off() {
    for (config, is_on) in [
        ("{ \"organizeImports\": { \"enabled\": false } }\n", false),
        (
            "{ \"organizeImports\": { \"enabled\": true }, \"linter\": { \"enabled\": false } }\n",
            true,
        ),
    ] {
        let repo = Repo::new(&[
            ("biome.json", config),
            (
                "a.js",
                "import b from \"b\";\nimport a from \"a\";\na(b);\n",
            ),
        ]);
        let out = repo.rasp(&["config", "migrate"]);
        let table = repo.read("rasp.toml");
        assert_eq!(table.contains("organize-imports"), is_on, "{out}\n{table}");
    }
}

#[test]
fn prettier_settings_in_package_json_move_with_the_ignore_file() {
    let repo = Repo::new(&[
        (
            "package.json",
            "{\n  \"name\": \"shop\",\n  \"prettier\": { \"semi\": false }\n}\n",
        ),
        (".prettierignore", "made\n"),
        ("a.js", "const a = 1;\n"),
        ("made/a.js", "const  a = 1;\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(!repo.exists(".prettierignore"), "{out}");
    assert!(!repo.read("package.json").contains("prettier"), "{out}");
    drop(repo.rasp(&["fmt"]));
    assert_eq!(repo.read("a.js"), "const a = 1\n", "{out}");
    assert_eq!(repo.read("made/a.js"), "const  a = 1;\n", "{out}");
}

#[test]
fn a_black_exclude_of_a_part_of_a_name_still_leaves_the_files_out() {
    for (regex, file, other) in [
        (r"_pb2\.py$", "shop_pb2.py", "shop.py"),
        ("gen_", "app/gen_shop/cart.py", "app/shop/cart.py"),
        (r"\.pyi$", "shop.pyi", "shop.py"),
        (r"/build/|_pb2\.py$", "app/shop_pb2.py", "app/shop.py"),
        ("/made/by/", "app/made/by/shop.py", "app/made/shop.py"),
        ("pb2.py", "shop_pb2.py", "shop.py"),
        ("generated", "app/shop_generated.py", "app/shop.py"),
        ("data/cases", "app/data/cases/shop.py", "app/data/shop.py"),
        ("^/docs", "docs_old/shop.py", "app/docs/shop.py"),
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
        let written: serde_json::Value = toml::from_str(&repo.read("rasp.toml")).unwrap();
        assert!(
            written["lint"]["javascript"]["overrides"]
                .as_array()
                .is_none_or(Vec::is_empty),
            "{out}"
        );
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
    let written: serde_json::Value = toml::from_str(&repo.read("rasp.toml")).unwrap();
    assert_eq!(
        written["lint"]["javascript"]["overrides"][0]["files"],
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
fn an_override_with_only_a_level_keeps_the_options_of_the_rule() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            "{ \"rules\": { \"no-console\": [\"error\", { \"allow\": [\"warn\"] }] },\n  \"overrides\": [{ \"files\": [\"scripts/**\"], \"rules\": { \"no-console\": \"warn\" } }] }\n",
        ),
        ("scripts/a.js", "console.warn(1);\n"),
        ("a.js", "console.warn(1);\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(!repo.exists(".eslintrc.json"), "{out}");
    let (code, found) = repo.rasp_with(&["lint"], None);
    assert_eq!(code, 0, "{found}");
    assert!(!found.contains("no-console"), "{found}");
}

#[test]
fn eslint_settings_with_unclear_options_or_readers_below_are_kept() {
    let options = "{ \"rules\": { \"no-console\": [\"error\", { \"allow\": [\"warn\"] }] },\n  \"overrides\": [{ \"files\": [\"*.ts\"], \"rules\": { \"no-console\": [\"error\", { \"allow\": [\"info\"] }] } },\n    { \"files\": [\"scripts/**\"], \"rules\": { \"no-console\": \"warn\" } }] }\n";
    let plain = "{ \"rules\": { \"no-var\": \"error\" } }\n";
    let ignore = "{\n  \"name\": \"shop\",\n  \"eslintIgnore\": [\"made\"]\n}\n";
    let below = "packages/a/.eslintrc.json";
    let package = "packages/a/package.json";
    let inside = "{ \"eslintConfig\": { \"extends\": \"../../.eslintrc.json\" } }\n";
    for (config, other, text, named) in [
        (options, "b.js", "var b;\n", "options of rule no-console"),
        (plain, "package.json", ignore, "eslintIgnore"),
        (plain, below, "{ \"rules\": {} }\n", below),
        (plain, package, inside, package),
    ] {
        let repo = Repo::new(&[
            (".eslintrc.json", config),
            (other, text),
            ("a.js", "let a;\n"),
        ]);
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        assert!(repo.exists(".eslintrc.json"), "{out}");
        assert!(out.contains(named), "{out}");
    }
    let apart = [
        (".eslintrc.json", plain),
        (below, "{ \"root\": true }\n"),
        ("a.js", "let a;\n"),
    ];
    let repo = Repo::new(&apart);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(
        !out.contains("what packages/a/.eslintrc.json takes"),
        "{out}"
    );
}

#[test]
fn folders_that_flake8_leaves_out_are_still_formatted() {
    let repo = Repo::new(&[
        (".flake8", "[flake8]\nexclude = tests, ./top, made/*\n"),
        ("tests/a.py", "import os\nx = {  }\n"),
        ("b/tests/a.py", "import os\n"),
        ("top/a.py", "import os\n"),
        ("b/top/a.py", "import os\n"),
        ("made/a.py", "import os\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(!repo.exists(".flake8"), "{out}");
    let (_, found) = repo.rasp_with(&["lint", "--output-format", "concise"], None);
    let found: Vec<&str> = found.lines().filter(|line| line.contains("F401")).collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].replace('\\', "/").starts_with("b/top/a.py"),
        "{found:?}"
    );
    drop(repo.rasp(&["fmt"]));
    assert_eq!(repo.read("tests/a.py"), "import os\n\nx = {}\n");
}

#[test]
fn a_part_of_a_path_in_an_exclude_of_black_holds_at_every_depth() {
    for (regex, path) in [
        ("_pb2\\.py$", "a/user_pb2.py"),
        ("/(app/gen|docs)/", "a/app/gen/b.py"),
    ] {
        let config = format!("[tool.black]\nextend-exclude = '{regex}'\n");
        let repo = Repo::new(&[
            ("pyproject.toml", &config),
            (path, "x = {  }\n"),
            ("b.py", "x = {  }\n"),
        ]);
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        drop(repo.rasp(&["fmt"]));
        assert_eq!(repo.read(path), "x = {  }\n", "{out}");
        assert_eq!(repo.read("b.py"), "x = {}\n", "{out}");
    }
}

#[test]
fn globs_of_biome_1_hold_at_every_depth() {
    let bad = "debugger;\n";
    for (key, glob, found) in [
        ("ignore", "made", &["src/a.ts", "src/b/a.ts"][..]),
        ("ignore", "src/*.ts", &["b/made/a.ts"]),
        (
            "ignore",
            "**/made",
            &["b/made/a.ts", "src/a.ts", "src/b/a.ts"],
        ),
        ("include", "made", &["b/made/a.ts"]),
    ] {
        let config = format!("{{ \"linter\": {{ \"{key}\": [\"{glob}\"] }} }}\n");
        let repo = Repo::new(&[
            ("biome.json", &config),
            ("b/made/a.ts", bad),
            ("src/a.ts", bad),
            ("src/b/a.ts", bad),
        ]);
        let out = repo.rasp(&["config", "migrate"]);
        let (_, said) = repo.rasp_with(&["lint", "--output-format", "unix"], None);
        let said = said.replace('\\', "/");
        let errors: Vec<&str> = said
            .lines()
            .filter(|line| line.contains(": error"))
            .filter_map(|line| line.split(':').next())
            .collect();
        assert_eq!(errors, found, "{key} {glob}\n{said}\n{out}");
    }
}

#[cfg(unix)]
#[test]
fn a_move_that_is_stopped_before_its_proof_is_undone() {
    use std::os::unix::fs::PermissionsExt as _;
    signals::are_heard();
    let old = "{ \"semi\": false }\n";
    let repo = Repo::new(&[(".prettierrc", old)]);
    let of_the_old = repo.root.join(".prettierrc");
    let secret = std::fs::Permissions::from_mode(0o600);
    std::fs::set_permissions(&of_the_old, secret).unwrap();
    for number in 0..3000 {
        let text = format!("const  a{number} = [1,2,  3];\n").repeat(20);
        std::fs::write(repo.root.join(format!("{number}.js")), text).unwrap();
    }
    let mut run = Command::new(RASP)
        .args(["config", "migrate", "--remove-sources"])
        .current_dir(&repo.root)
        .env("RASP_NO_CACHE", "1")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    while repo.exists(".prettierrc") {
        assert!(run.try_wait().unwrap().is_none(), "it ended with no move");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let id = run.id().to_string();
    let sent = Command::new("kill").args(["-INT", &id]).status().unwrap();
    assert!(sent.success());
    assert!(!run.wait().unwrap().success());
    assert_eq!(repo.read(".prettierrc"), old);
    let mode = of_the_old.metadata().unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "the mode");
    assert!(!repo.exists("rasp.toml"));
}

#[cfg(unix)]
#[test]
fn a_config_that_is_put_back_after_its_proof_keeps_its_mode() {
    use std::os::unix::fs::PermissionsExt as _;
    let repo = Repo::new(&[
        (".prettierrc", "semi: false\n"),
        ("pkg/.prettierrc", "tabWidth: 8\n"),
        ("pkg/a.js", "if (a) { b() }\n"),
    ]);
    let old = repo.root.join(".prettierrc");
    std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o600)).unwrap();
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(out.contains("would find something else"), "{out}");
    let mode = old.metadata().unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "{out}");
}

#[test]
fn a_setting_for_ruff_that_rasp_toml_beats_keeps_its_old_config() {
    let pyproject = "[project]\nname = \"a\"\n\n[tool.black]\nline-length = 120\n";
    let flake8 = "[flake8]\nmax-line-length = 100\nselect = F,E501\n";
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "[fmt]\nprint_width = 80\n\n[lint.python.lint]\nselect = [\"F\"]\n",
        ),
        ("pyproject.toml", pyproject),
        (".flake8", flake8),
        (".isort.cfg", "[settings]\nprofile = black\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    for said in [
        "not imported line-length = 120: rasp.toml sets line-length = 80",
        "not imported lint.select = [\"F\", \"E501\"]: rasp.toml sets lint.select = [\"F\"]",
        "not imported lint.extend-select = [\"I\"]: rasp.toml sets lint.select = [\"F\"]",
        "imported lint.pycodestyle.max-line-length = 100",
    ] {
        assert!(out.contains(said), "{said}\n{out}");
    }
    assert_eq!(repo.read(".flake8"), flake8, "{out}");
    assert!(repo.exists(".isort.cfg"), "{out}");
    assert!(repo.read("pyproject.toml").contains("[tool.black]\n"));
    assert!(!repo.read("pyproject.toml").contains("E501"), "{out}");
}

#[test]
fn a_setting_for_ruff_that_rasp_toml_has_too_is_imported() {
    let repo = Repo::new(&[
        (
            "rasp.toml",
            "[lint.python]\nselect = [\"F\"]\n\n[lint.python.per-file-ignores]\n\"b.py\" = [\"F\"]\n",
        ),
        ("a.py", "import os\n"),
        ("b.py", "import os\n"),
        (
            ".flake8",
            "[flake8]\nselect = F\nper-file-ignores =\n    b.py:F\n",
        ),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(!out.contains("not imported"), "{out}");
    assert!(!repo.exists(".flake8"), "{out}");
    let (_, said) = repo.rasp_with(&["lint"], None);
    assert!(said.contains("a.py") && !said.contains("b.py"), "{said}");
}

#[test]
fn a_file_at_the_top_that_flake8_leaves_out_hides_no_other_of_that_name() {
    for exclude in ["./setup.py", "./set*.py", "**/setup.py"] {
        let flake8 = format!("[flake8]\nselect = F\nexclude = {exclude}\n");
        let repo = Repo::new(&[
            ("setup.py", "import os\n"),
            ("sub/setup.py", "import os\n"),
            (".flake8", &flake8),
        ]);
        let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
        let (_, said) = repo.rasp_with(&["lint"], None);
        let of_sub = said.lines().any(|line| line.trim() == "sub/setup.py");
        let of_the_top = said.lines().any(|line| line.trim() == "setup.py");
        let is_at_the_top = exclude.starts_with("./");
        assert_eq!(
            (of_sub, of_the_top),
            (is_at_the_top, !is_at_the_top),
            "{out}\n{said}"
        );
    }
}

#[test]
fn an_eslintignore_that_takes_a_file_back_keeps_the_config() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            r#"{ "rules": { "no-alert": "error" }, "ignorePatterns": ["src/*"] }"#,
        ),
        (".eslintignore", "dist\n!src/a.js\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(
        out.contains("not imported the lines of .eslintignore"),
        "{out}"
    );
    assert!(repo.exists(".eslintrc.json"), "{out}");
}

#[test]
fn a_second_run_does_not_double_the_overrides_of_eslint() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            "{ \"overrides\": [{ \"files\": [\"*.ts\"], \"rules\": { \"no-var\": \"error\" } }] }\n",
        ),
        (
            ".oxlintrc.json",
            "{ \"rules\": { \"no-eval\": \"error\" } }\n",
        ),
        ("a.js", "let a;\n"),
    ]);
    drop(repo.rasp(&["config", "migrate"]));
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    assert!(!repo.exists(".oxlintrc.json"), "{out}");
    let table = repo.read("rasp.toml");
    assert_eq!(table.matches("overrides]]").count(), 1, "{table}");
}

#[test]
fn a_dot_in_an_exclude_of_flake8_leaves_nothing_out() {
    let repo = Repo::new(&[
        (".flake8", "[flake8]\nexclude = .git,.\n"),
        ("a.py", "import os\n"),
    ]);
    drop(repo.rasp(&["config", "migrate", "--remove-sources"]));
    let (_, said) = repo.rasp_with(&["lint"], None);
    assert!(said.contains("F401"), "{said}");
}

#[test]
fn a_name_of_black_says_nothing_about_the_folder_of_the_project() {
    let mut repo = Repo::new(&[
        (
            "builds/shop/pyproject.toml",
            "[tool.black]\nextend-exclude = 'build'\n",
        ),
        ("builds/shop/a.py", "a  = 1\n"),
        ("builds/shop/rebuild.py", "a  = 1\n"),
    ]);
    std::fs::rename(repo.root.join(".git"), repo.root.join("builds/shop/.git")).unwrap();
    repo.root = repo.root.join("builds/shop");
    drop(repo.rasp(&["config", "migrate", "--remove-sources"]));
    let said = repo.rasp(&["fmt"]);
    for (name, text) in [("a.py", "a = 1\n"), ("rebuild.py", "a  = 1\n")] {
        assert_eq!(repo.read(name), text, "{name}: {said}");
    }
}

#[test]
fn a_config_that_could_not_be_moved_is_not_counted() {
    let biome = r#"{
  "formatter": { "indentStyle": "space", "indentWidth": 4 },
  "files": { "includes": ["**/*.js", "!**/vendor/**", "**/vendor/keep.js"] },
  "linter": { "rules": { "suspicious": { "noDebugger": "error" } } }
}
"#;
    let repo = Repo::new(&[("biome.json", biome)]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(!repo.exists("rasp.toml"), "{out}");
    assert!(out.contains("Migrated 0 of 2 configs"), "{out}");
    assert!(
        out.contains(
            "not imported any of these settings: one of the globs of `includes` takes files back in"
        ),
        "{out}"
    );
    let typos = "[default.extend-words]\nfoo = \"foo\"\n";
    let repo = Repo::new(&[("biome.json", biome), ("_typos.toml", typos)]);
    let out = repo.rasp(&["config", "migrate"]);
    assert!(out.contains("Migrated 1 of 3 configs"), "{out}");
}

#[cfg(unix)]
fn with_npx(repo: &Repo, script: &str) -> String {
    use std::os::unix::fs::PermissionsExt as _;
    let bin = repo.root.parent().unwrap().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let npx = bin.join("npx");
    std::fs::write(&npx, script).unwrap();
    std::fs::set_permissions(&npx, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    format!("{}:{path}", bin.display())
}

#[cfg(unix)]
#[test]
fn a_flat_config_is_read_where_npm_is_not_the_package_manager() {
    let package =
        r#"{ "devEngines": { "packageManager": { "name": "pnpm", "onFail": "error" } } }"#;
    let script = "#!/bin/sh\nif [ \"$npm_config_force\" != true ]; then echo EBADDEVENGINES >&2; exit 1; fi\nwhile [ \"$1\" != --output-file ]; do shift; done\necho '{\"rules\":{\"eqeqeq\":\"error\"}}' > \"$2\"\n";
    let repo = Repo::new(&[
        ("package.json", package),
        ("eslint.config.js", "export default [];\n"),
    ]);
    let path = with_npx(&repo, script);
    let (code, out) = repo.rasp_with(&["config", "migrate"], Some(Path::new(&path)));
    assert_eq!(code, 0, "{out}");
    assert_eq!(repo.javascript()["rules"]["eqeqeq"], "error", "{out}");
}

#[cfg(unix)]
#[test]
fn the_other_configs_move_when_the_eslint_config_cannot() {
    let repo = Repo::new(&[
        ("eslint.config.js", "import a from \"gone\";\n"),
        (".prettierrc", "semi: false\n"),
    ]);
    let path = with_npx(&repo, "#!/bin/sh\nexit 1\n");
    let args = ["config", "migrate", "--remove-sources"];
    let (code, out) = repo.rasp_with(&args, Some(Path::new(&path)));
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("Migrated 1 of 2 configs"), "{out}");
    assert!(repo.read("rasp.toml").contains("semi"), "{out}");
    assert!(repo.exists("eslint.config.js"), "{out}");
    assert!(!repo.exists(".prettierrc"), "{out}");
}

#[cfg(unix)]
#[test]
fn the_oxlint_config_waits_for_the_eslint_config_that_is_merged_into_it() {
    let files = [
        ("eslint.config.js", "import a from \"gone\";\n"),
        (
            ".oxlintrc.json",
            "{ \"rules\": { \"eqeqeq\": \"error\" } }\n",
        ),
        (".prettierrc", "semi: false\n"),
        ("a.js", "let a = 1;\n"),
    ];
    let merges = "#!/bin/sh\nwhile [ \"$1\" != --output-file ]; do shift; done\ngrep -q eqeqeq \"$2\" || exit 1\necho '{\"rules\":{\"eqeqeq\":\"error\",\"no-debugger\":\"error\"}}' > \"$2\"\n";
    let args = ["config", "migrate", "--remove-sources"];
    let in_one_run = Repo::new(&files);
    let path = with_npx(&in_one_run, merges);
    let (code, out) = in_one_run.rasp_with(&args, Some(Path::new(&path)));
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        in_one_run.javascript()["rules"]["no-debugger"],
        "error",
        "{out}"
    );
    let repo = Repo::new(&files);
    let path = with_npx(&repo, "#!/bin/sh\nexit 1\n");
    for run in [&args[..2], &args] {
        let (code, out) = repo.rasp_with(run, Some(Path::new(&path)));
        assert_eq!(code, 2, "{out}");
        assert!(
            out.contains("not imported any of its settings: the settings of eslint.config.js"),
            "{out}"
        );
        assert!(repo.exists(".oxlintrc.json"), "{out}");
        let config = repo.read("rasp.toml");
        assert!(config.contains("semi") && !config.contains("lint"), "{out}");
    }
    let path = with_npx(&repo, merges);
    let (code, out) = repo.rasp_with(&args, Some(Path::new(&path)));
    assert_eq!(code, 0, "{out}");
    assert_eq!(repo.javascript(), in_one_run.javascript(), "{out}");
    assert_eq!(repo.read("rasp.toml"), in_one_run.read("rasp.toml"));
}

#[cfg(unix)]
#[test]
fn an_oxlint_config_with_comments_beside_a_flat_config_stops_no_other_move() {
    let oxlint = "{\n  // ours\n  \"rules\": { \"eqeqeq\": \"error\" }\n}\n";
    let repo = Repo::new(&[
        ("eslint.config.js", "export default [];\n"),
        (".oxlintrc.json", oxlint),
        (".prettierrc", "semi: false\n"),
        ("a.js", "let a = 1;\n"),
    ]);
    let path = with_npx(&repo, "#!/bin/sh\nexit 1\n");
    let args = ["config", "migrate", "--remove-sources"];
    let (code, out) = repo.rasp_with(&args, Some(Path::new(&path)));
    assert_eq!(code, 2, "{out}");
    assert!(
        out.contains("not imported eslint.config.js: .oxlintrc.json has comments"),
        "{out}"
    );
    assert!(repo.read("rasp.toml").contains("semi = false"), "{out}");
    assert!(!repo.exists(".prettierrc"), "{out}");
    assert_eq!(repo.read(".oxlintrc.json"), oxlint, "{out}");
}

#[test]
fn a_prettier_plugin_that_is_built_in_is_not_named_as_left_out() {
    for (plugins, left_out) in [
        (r#"["prettier-plugin-svelte"]"#, None),
        (
            r#"["./node_modules/prettier-plugin-astro/dist/index.js"]"#,
            None,
        ),
        (
            r#"["prettier-plugin-astro", "prettier-plugin-sh"]"#,
            Some("plugins prettier-plugin-sh"),
        ),
    ] {
        let config = format!("{{ \"semi\": false, \"plugins\": {plugins} }}\n");
        let repo = Repo::new(&[(".prettierrc", &config), ("a.js", "let a = 1\n")]);
        let out = repo.rasp(&["fmt"]);
        assert_eq!(
            out.contains("option `plugins` is not supported"),
            left_out.is_some(),
            "{plugins}: {out}"
        );
        let out = repo.rasp(&["config", "migrate"]);
        match left_out {
            Some(named) => assert!(out.contains(&format!("left out {named}:")), "{out}"),
            None => assert!(!out.contains("plugins"), "{out}"),
        }
    }
}

#[cfg(unix)]
#[test]
fn migrations_of_one_project_take_turns() {
    use std::io::{BufRead as _, BufReader, Read as _};

    for command in ["config", "hooks"] {
        let repo = Repo::new(&[
            (".prettierrc", "{\"semi\": false}\n"),
            (".husky/pre-commit", "npm test\n"),
        ]);
        let other_run = std::fs::File::open(&repo.root).unwrap();
        other_run.lock().unwrap();
        let mut waiting = Command::new(RASP)
            .args([command, "migrate", "--remove-sources"])
            .current_dir(&repo.root)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = BufReader::new(waiting.stderr.take().unwrap());
        let mut line = String::new();
        _ = said.read_line(&mut line).unwrap();
        assert!(line.contains("starts when it is done"), "{command}: {line}");
        assert!(!repo.root.join("rasp.toml").exists(), "{command}");
        std::fs::write(repo.root.join("rasp.toml"), "[spell]\nhidden = true\n").unwrap();
        other_run.unlock().unwrap();
        let mut rest = String::new();
        _ = said.read_to_string(&mut rest).unwrap();
        assert!(waiting.wait().unwrap().success(), "{command}: {rest}");
        let config = std::fs::read_to_string(repo.root.join("rasp.toml")).unwrap();
        assert!(config.contains("hidden = true"), "{command}: {config}");
        let moved = ["npm test", "semi = false"];
        assert!(moved.iter().any(|text| config.contains(text)), "{config}");
    }
}

#[test]
fn a_second_migration_adds_no_override_again() {
    let repo = Repo::new(&[
        ("rasp.toml", "x =\n"),
        (
            ".eslintrc.json",
            r#"{ "overrides": [{ "files": ["*.ts"], "rules": { "no-var": "error" } }] }"#,
        ),
    ]);
    let moved = |run: &str| {
        let (code, out) = repo.rasp_with(&["config", "migrate"], None);
        assert_eq!(code, 0, "{run}: {out}");
        std::fs::read_to_string(repo.root.join(".oxlintrc.json")).unwrap()
    };
    let once = moved("first");
    assert!(once.contains("no-var"), "{once}");
    assert_eq!(moved("second"), once);
}

#[test]
fn an_override_of_eslint_that_stands_twice_keeps_its_last_word() {
    let repo = Repo::new(&[
        (
            ".eslintrc.json",
            "{ \"overrides\": [{ \"files\": [\"*.js\"], \"rules\": { \"no-var\": \"error\" } }, { \"files\": [\"a.js\"], \"rules\": { \"no-var\": \"off\" } }, { \"files\": [\"*.js\"], \"rules\": { \"no-var\": \"error\" } }] }\n",
        ),
        ("a.js", "var a;\n"),
    ]);
    let out = repo.rasp(&["config", "migrate", "--remove-sources"]);
    let table = repo.read("rasp.toml");
    assert_eq!(table.matches("overrides]]").count(), 3, "{table}\n{out}");
}

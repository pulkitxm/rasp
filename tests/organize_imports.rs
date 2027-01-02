use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const ON: &str = "[lint.javascript]\nplugins = []\n\n[lint.javascript.rules]\n\"biome/organize-imports\" = \"error\"\n";

struct Repo {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Repo {
    fn new(config: &str, files: &BTreeMap<String, String>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(status.success());
        std::fs::write(root.join("rasp.toml"), config).unwrap();
        for (name, text) in files {
            std::fs::write(root.join(name), text).unwrap();
        }
        Self { _dir: dir, root }
    }

    fn lint(&self, args: &[&str]) -> (i32, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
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

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap()
    }
}

fn fixtures(side: &str) -> BTreeMap<String, String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/organize-imports")
        .join(side);
    std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let text = std::fs::read_to_string(entry.path()).unwrap();
            let name = entry.file_name().into_string().unwrap();
            (name, text.replace("\r\n", "\n"))
        })
        .collect()
}

fn one(config: &str, text: &str) -> Repo {
    let files = BTreeMap::from([("a.ts".to_owned(), text.to_owned())]);
    Repo::new(config, &files)
}

#[test]
fn imports_are_sorted_as_biome_sorts_them_and_a_second_run_changes_nothing() {
    let (before, after) = (fixtures("before"), fixtures("after"));
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>()
    );
    let repo = Repo::new(ON, &before);
    let (code, out) = repo.lint(&[]);
    assert_eq!(code, 1, "{out}");
    for (name, text) in &before {
        assert_eq!(out.contains(name), after[name] != *text, "{name}: {out}");
    }
    for _ in 0..2 {
        let (code, out) = repo.lint(&["--fix"]);
        assert_eq!(code, 0, "{out}");
        for (name, text) in &after {
            assert_eq!(repo.read(name), *text, "{name}");
        }
    }
    let (code, out) = repo.lint(&[]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn a_js_file_with_jsx_is_sorted_too() {
    let text = "import { b } from \"b\";\nimport { a } from \"a\";\n\nexport const Sign = () => <p title={a}>{b}</p>;\n";
    for name in ["a.js", "a.mjs", "a.jsx"] {
        let files = BTreeMap::from([(name.to_owned(), text.to_owned())]);
        let repo = Repo::new(ON, &files);
        let (code, out) = repo.lint(&["--fix"]);
        assert_eq!(code, 0, "{name}: {out}");
        let after = repo.read(name);
        assert!(after.starts_with("import { a }"), "{name}: {after}");
    }
}

#[test]
fn an_import_for_its_side_effect_is_never_crossed() {
    for polyfill in ["import", "import {} from"] {
        let text = format!(
            "import z from \"z\";\n{polyfill} \"./polyfill\";\nimport a from \"a\";\n\nexport default [a, z];\n"
        );
        let repo = one(ON, &text);
        let (code, out) = repo.lint(&["--fix"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(repo.read("a.ts"), text);
    }
}

#[test]
fn sorting_never_moves_code_or_names_into_a_comment() {
    for text in [
        "import b from \"b\"; // b\nimport a from \"a\"; start(a, b);\n",
        "import { b, a } from \"b\" // both\nimport c from \"a\"\n\n;[a, b, c].forEach(log)\n",
        "import b from \"b\"\nimport a from \"a\"\n\n;(function () {})(a, b)\n",
        "import { b, a, // all\n} from \"b\";\n\nlog(a, b);\n",
        "#!/usr/bin/env node\nimport b from \"b\"; import a from \"a\";\n\nlog(a, b);\n",
        "export { b } from \"b\" // b\nexport { a } from \"a\"; export const c = 1;\n",
    ] {
        let repo = one(ON, text);
        let (code, out) = repo.lint(&["--fix"]);
        assert_eq!(code, 1, "{text}\n{out}");
        assert!(out.contains("organize-imports"), "{text}\n{out}");
        assert_eq!(repo.read("a.ts"), text);
    }
}

#[test]
fn imports_stay_as_they_are_until_the_rule_is_set() {
    let text =
        "import { b } from \"b\";\nimport { a } from \"a\";\n\nexport const list = [a, b];\n";
    for config in [
        "",
        "[lint.javascript.categories]\nstyle = \"error\"\n",
        &ON.replace("error", "off"),
    ] {
        let repo = one(config, text);
        let (_, out) = repo.lint(&["--fix"]);
        assert!(!out.contains("organize-imports"), "{config}: {out}");
        assert_eq!(repo.read("a.ts"), text, "{config}");
    }
}

#[test]
fn groups_and_the_order_of_names_can_be_set() {
    let config = "[lint.javascript.rules.\"biome/organize-imports\"]\nlevel = \"warn\"\ngroups = [\":PATH:\", \":BLANK_LINE:\", \":PACKAGE:\"]\nidentifierOrder = \"lexicographic\"\n";
    let text = "import { b2, b10 } from \"b\";\nimport { a } from \"./a\";\n\nexport const list = [a, b2, b10];\n";
    let repo = one(config, text);
    let (code, out) = repo.lint(&["--fix"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        repo.read("a.ts"),
        "import { a } from \"./a\";\n\nimport { b10, b2 } from \"b\";\n\nexport const list = [a, b2, b10];\n"
    );
    let wrong = config.replace("identifierOrder", "identifierorder");
    let (code, out) = one(&wrong, text).lint(&[]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("identifierorder"), "{out}");
}

#[test]
fn a_biome_json_brings_its_import_order_along() {
    let text =
        "import { b } from \"b\";\nimport { a } from \"a\";\n\nexport const list = [a, b];\n";
    let cases = [
        (
            "{ \"linter\": { \"rules\": { \"preset\": \"none\" } } }",
            true,
        ),
        (
            "{ \"linter\": { \"enabled\": false }, \"assist\": { \"actions\": { \"source\": { \"organizeImports\": \"on\" } } } }",
            true,
        ),
        (
            "{ \"linter\": { \"rules\": { \"preset\": \"none\" } }, \"assist\": { \"enabled\": false } }",
            false,
        ),
        (
            "{ \"linter\": { \"rules\": { \"preset\": \"none\" } }, \"assist\": { \"actions\": { \"source\": { \"organizeImports\": \"off\" } } } }",
            false,
        ),
        (
            "{ \"linter\": { \"rules\": { \"preset\": \"none\" } }, \"overrides\": [{ \"includes\": [\"a.ts\"], \"assist\": { \"enabled\": false } }] }",
            false,
        ),
    ];
    for (biome, is_sorted) in cases {
        let repo = one("", text);
        std::fs::write(repo.root.join("biome.json"), biome).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["config", "migrate"])
            .current_dir(&repo.root)
            .env("NO_COLOR", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        let out = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
        assert!(output.status.success(), "{biome}: {out}");
        let (_, found) = repo.lint(&[]);
        assert_eq!(
            found.contains("organize-imports"),
            is_sorted,
            "{biome}: {out}{found}{}",
            repo.read("rasp.toml")
        );
    }
}

#[test]
fn an_import_with_attributes_is_never_merged() {
    let text = "import { a } from \"./a.json\" with { type: \"json\" };\nimport { b } from \"./a.json\";\n\nexport default [a, b];\n";
    let repo = one(ON, text);
    drop(repo.lint(&["--fix"]));
    let after = repo.read("a.ts");
    for line in text.lines() {
        assert!(after.contains(line), "{after}");
    }
}

#[test]
fn imports_below_comments_that_begin_or_end_alike_are_sorted() {
    for (text, sorted) in [
        (
            "import { a } from \"a\";\n// the till\nimport { t } from \"t\";\n// the shop\nimport { s } from \"s\";\n\nlog(a, s, t);\n",
            "import { a } from \"a\";\n// the shop\nimport { s } from \"s\";\n// the till\nimport { t } from \"t\";\n\nlog(a, s, t);\n",
        ),
        (
            "import { t } from \"t\"; // old till\nimport { s } from \"s\"; // a till\n\nlog(s, t);\n",
            "import { s } from \"s\"; // a till\nimport { t } from \"t\"; // old till\n\nlog(s, t);\n",
        ),
    ] {
        let repo = one(ON, text);
        let (code, out) = repo.lint(&["--fix"]);
        assert_eq!((code, repo.read("a.ts").as_str()), (0, sorted), "{out}");
    }
}

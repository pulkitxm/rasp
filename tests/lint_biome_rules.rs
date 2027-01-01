use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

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

    fn write(&self, name: &str, text: &str) {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn found(&self) -> Places {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--format", "json"])
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_NO_CACHE", "1")
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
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
    assert_eq!(expected.len(), 34);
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

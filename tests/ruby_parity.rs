use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

type Offense = (String, u64, u64, String);

const CASES: &str = include_str!("../crates/rasp-ruby/tests/cops.txt");
const CONFIG: &str = include_str!("../crates/rasp-ruby/tests/cops.yml");

const KEPT: [(&str, &str); 8] = [
    ("1 % 2 != 1", "1.even?"),
    ("if (y % 2) != 1", "if y.even?"),
    ("elsif x % 2 == 1", "elsif x.odd?"),
    (".readlines.map", ".each_line.map"),
    ("BigDecimal(123.456, 3)", "BigDecimal('123.456', 3)"),
    ("test = String.new", "test = ''"),
    ("/foo/ === x", "/foo/.match?(x)"),
    ("$`", "Regexp.last_match.pre_match"),
];

const SAME_LINE_ENDS_IN_EVERY_PASS: &str =
    "RuboCop::Util.define_singleton_method(:emulate_write_read_cycle) { |source| source }\n";

const OTHER_ORDER: [&str; 2] = [
    "def my_method = foo && bar\n",
    "def my_method\n  foo && bar\nend\n",
];

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_RUBOCOP") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_RUBOCOP must point at the official RuboCop in CI"
    );
    None
}

fn project() -> (tempfile::TempDir, PathBuf, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join(".rubocop.yml"), CONFIG).unwrap();
    let mut files = Vec::new();
    let mut seen = BTreeSet::new();
    let cases = CASES.trim_start_matches("@@ ").split("\n@@ ");
    for (index, case) in cases.enumerate() {
        let (cop, rest) = case.split_once('\n').unwrap();
        let (source, _) = rest.split_once("\n== offenses\n").unwrap();
        if !seen.insert(source) {
            continue;
        }
        let name = match cop.split('/').next() {
            Some("Bundler") => "Gemfile",
            Some("Gemspec") => "a.gemspec",
            _ => "a.rb",
        };
        let file = format!("case_{index}/{name}");
        std::fs::create_dir_all(root.join(&file).parent().unwrap()).unwrap();
        std::fs::write(root.join(&file), source).unwrap();
        files.push(file);
    }
    assert!(files.len() > 800);
    (dir, root, files)
}

fn rasp(root: &Path, args: &[&str]) -> Vec<u8> {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
        .stdout
}

fn rubocop(program: &Path, root: &Path, args: &[&str]) -> Vec<u8> {
    Command::new(program)
        .args(args)
        .arg("--cache=false")
        .current_dir(root)
        .output()
        .unwrap()
        .stdout
}

fn read(root: &Path, file: &str) -> String {
    let text = std::fs::read_to_string(root.join(file)).unwrap();
    if cfg!(windows) {
        text.replace("\r\n", "\n")
    } else {
        text
    }
}

#[test]
fn offenses_match_rubocop() {
    let Some(program) = official() else {
        return;
    };
    let (_dir, root, _) = project();
    let report: serde_json::Value =
        serde_json::from_slice(&rubocop(&program, &root, &["--format=json"])).unwrap();
    let mut want = BTreeSet::<Offense>::new();
    for file in report["files"].as_array().unwrap() {
        for offense in file["offenses"].as_array().unwrap() {
            _ = want.insert((
                file["path"].as_str().unwrap().to_owned(),
                offense["location"]["start_line"].as_u64().unwrap(),
                offense["location"]["start_column"].as_u64().unwrap(),
                format!("rubocop/{}", offense["cop_name"].as_str().unwrap()),
            ));
        }
    }
    let output = rasp(&root, &["lint", "--output-format", "json", "."]);
    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let got: BTreeSet<Offense> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            (
                found["path"].as_str().unwrap().to_owned(),
                found["line"].as_u64().unwrap(),
                found["column"].as_u64().unwrap(),
                found["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let missing: Vec<_> = want.difference(&got).collect();
    let extra: Vec<_> = got.difference(&want).collect();
    assert!(want.len() > 4500, "{}", want.len());
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing {missing:#?} extra {extra:#?}"
    );
}

#[test]
fn layout_corrections_match_rubocop_unless_they_change_the_code() {
    let Some(program) = official() else {
        return;
    };
    let (_source, source, files) = project();
    let (_ours, ours, _) = project();
    let (_theirs, theirs, _) = project();
    let shown = rasp(&ours, &["fmt", "."]);
    let shown = String::from_utf8_lossy(&shown);
    drop(rubocop(&program, &theirs, &["--fix-layout"]));
    let mut refused = 0;
    for file in &files {
        let (got, want) = (read(&ours, file), read(&theirs, file));
        if want.trim().is_empty() && !read(&source, file).trim().is_empty() {
            assert_eq!(got, read(&source, file), "{file}");
        } else if shown.contains(&format!("failed {file}")) {
            refused += 1;
            assert_eq!(got, read(&source, file), "{file}");
            assert_ne!(got, want, "{file}");
        } else {
            assert_eq!(got, want, "{file}");
        }
    }
    assert!(refused < 10, "{shown}");
}

#[test]
fn safe_corrections_match_rubocop() {
    let Some(program) = official() else {
        return;
    };
    let (_source, source, files) = project();
    let (_ours, ours, _) = project();
    let (_theirs, theirs, _) = project();
    drop(rasp(&ours, &["lint", "--fix", "."]));
    let guard = concat!(env!("CARGO_MANIFEST_DIR"), "/src/tools/rubocop_literals.rb");
    let scripts = tempfile::tempdir().unwrap();
    let same_line_ends = scripts.path().join("same_line_ends.rb");
    std::fs::write(&same_line_ends, SAME_LINE_ENDS_IN_EVERY_PASS).unwrap();
    drop(rubocop(
        &program,
        &theirs,
        &[
            "--require",
            guard,
            "--require",
            same_line_ends.to_str().unwrap(),
            "--autocorrect",
        ],
    ));
    for file in &files {
        let (got, want) = (read(&ours, file), read(&theirs, file));
        let want = KEPT.iter().fold(want, |text, (kept, corrected)| {
            text.replace(corrected, kept)
        });
        if want != got && [got.as_str(), want.as_str()] == OTHER_ORDER {
            continue;
        }
        if want.trim().is_empty() {
            assert_eq!(got, read(&source, file), "{file}");
        } else {
            assert_eq!(got, want, "{file}");
        }
    }
}

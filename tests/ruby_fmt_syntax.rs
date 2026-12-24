use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const BROKEN: &str = "def é\n  1 +\nend end\n";
const NEW: &str = "def f(x) = {x:}\n";
const QUIET: &str =
    "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n  TargetRubyVersion: 2.7\n";

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_RUBOCOP") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_RUBOCOP must point at the official rubocop in CI"
    );
    None
}

struct Project {
    rubocop: PathBuf,
    dir: tempfile::TempDir,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Option<Self> {
        let rubocop = official()?;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        for (rel, text) in files {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Some(Self { rubocop, dir })
    }

    fn fmt(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .args(args)
            .current_dir(self.dir.path())
            .env("RASP_RUBOCOP", &self.rubocop)
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(rel)).unwrap()
    }
}

fn told(output: &Output) -> String {
    [&output.stdout, &output.stderr]
        .map(|bytes| String::from_utf8_lossy(bytes))
        .concat()
}

#[test]
fn a_ruby_file_that_does_not_parse_is_never_called_formatted() {
    let windows = BROKEN.replace('\n', "\r\n");
    let marked = format!("\u{feff}{}", BROKEN.trim_end());
    let files = [
        (".rubocop.yml", QUIET),
        ("a/broken.rb", BROKEN),
        ("a/my file.rb", &*windows),
        ("a/marked.rb", &*marked),
        ("a/new.rb", NEW),
        ("a/ugly.rb", "x  =  1\n"),
        ("a/empty.rb", ""),
        (
            "b/.rubocop.yml",
            &*format!("{QUIET}  Exclude: [\"*.rb\"]\n"),
        ),
        ("b/excluded.rb", BROKEN),
    ];
    let Some(project) = Project::new(&files) else {
        return;
    };
    for args in [&["--check", "."][..], &["."], &["--check", "."]] {
        let output = project.fmt(args);
        let told = told(&output);
        assert_eq!(output.status.code(), Some(2), "{told}");
        for name in ["broken.rb", "my file.rb", "marked.rb", "new.rb"] {
            let line = told.lines().find(|line| line.contains(name));
            assert!(
                line.is_some_and(|line| line.contains("(read as Ruby 2.7)")),
                "{name}: {told}"
            );
        }
        assert!(told.contains("3:1: unexpected token kEND"), "{told}");
        assert!(told.contains("4 files could not be formatted"), "{told}");
        assert!(!told.contains("excluded.rb"), "{told}");
    }
    assert_eq!(project.read("a/ugly.rb"), "x = 1\n");
    for (rel, text) in files.iter().filter(|(rel, _)| *rel != "a/ugly.rb") {
        assert_eq!(project.read(rel), *text, "{rel}");
    }
}

#[test]
fn a_single_ruby_file_that_does_not_parse_fails() {
    let Some(project) = Project::new(&[(".rubocop.yml", QUIET), ("a.rb", BROKEN)]) else {
        return;
    };
    let output = project.fmt(&["--check", "a.rb"]);
    assert_eq!(output.status.code(), Some(2), "{}", told(&output));
    assert!(told(&output).contains("a.rb"), "{}", told(&output));
}

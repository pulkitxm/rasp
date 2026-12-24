use std::path::{Path, PathBuf};
use std::process::Command;

const UGLY: &str = "x  =  1\nputs  x\n";
const NEAT: &str = "x = 1\nputs x\n";

const BROKEN: [(&str, &str); 7] = [
    ("open.rb", "class A\n      x  = 1\n"),
    ("def.rb", "def (\n"),
    ("own code/end.rb", "x  =  1\nend\n"),
    ("crlf.rb", "class A\r\n  x  = 1\r\n"),
    ("bom.rb", "\u{feff}class A\n  x  = 'é'"),
    ("heredoc.rb", "x  =  <<~TEXT\n  é\n"),
    ("Rakefile", "task  :a do\n"),
];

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

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    for (rel, text) in files {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn rasp(root: &Path, rubocop: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_RUBOCOP", rubocop)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

#[test]
fn a_ruby_file_that_does_not_parse_is_named_and_fails_the_run() {
    let Some(rubocop) = official() else {
        return;
    };
    let mut files = BROKEN.to_vec();
    files.push(("fine.rb", UGLY));
    let dir = project(&files);
    for args in [
        &["fmt", "--check"][..],
        &["fmt"],
        &["fmt"],
        &["fmt", "--check"],
    ] {
        let (code, text) = rasp(dir.path(), &rubocop, args);
        assert_eq!(code, Some(2), "{args:?}: {text}");
        for (name, source) in BROKEN {
            assert!(
                text.contains(&format!("failed {name}  ")),
                "{args:?} {name}: {text}"
            );
            let left = std::fs::read_to_string(dir.path().join(name)).unwrap();
            assert_eq!(left, source, "{name}");
        }
        assert!(text.contains("failed def.rb  Error: line "), "{text}");
        assert!(!text.contains("failed fine.rb"), "{args:?}: {text}");
    }
    let fine = std::fs::read_to_string(dir.path().join("fine.rb")).unwrap();
    assert_eq!(fine, NEAT);
}

#[test]
fn new_syntax_is_formatted_in_a_project_that_names_no_ruby_version() {
    let Some(rubocop) = official() else {
        return;
    };
    let ugly = "def add(x)  =  x + 1\n\nputs add(1)\n";
    let dir = project(&[("a.rb", ugly), ("old.rb", UGLY)]);
    let (code, text) = rasp(dir.path(), &rubocop, &["fmt"]);
    assert_eq!(code, Some(0), "{text}");
    let left = std::fs::read_to_string(dir.path().join("a.rb")).unwrap();
    assert_eq!(left, "def add(x) = x + 1\n\nputs add(1)\n");
    let (code, text) = rasp(dir.path(), &rubocop, &["fmt", "--check"]);
    assert_eq!(code, Some(0), "{text}");

    let dir = project(&[("a.rb", ugly), (".ruby-version", "2.7.8\n")]);
    let (code, text) = rasp(dir.path(), &rubocop, &["fmt"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("failed a.rb  Error: line 1: "), "{text}");
    assert!(text.contains("(read as Ruby 2.7)"), "{text}");
}

#[test]
fn a_ruby_file_that_parses_or_is_left_out_does_not_fail_the_check() {
    let Some(rubocop) = official() else {
        return;
    };
    let dir = project(&[
        (
            ".rubocop.yml",
            "AllCops:\n  TargetRubyVersion: 3.4\n  NewCops: disable\n  Exclude:\n    - 'broken/**/*'\nMetrics/MethodLength:\n  Max: 1\n",
        ),
        ("broken/a.rb", "class A\n"),
        ("empty.rb", ""),
        ("words.rb", "# é\nputs('é')"),
        (
            "new.rb",
            "Point = Data.define(:x, :y)\n\ndef add(x, y) = Point.new(x:, y:)\n\ndef long\n  a = 1\n  b = 2\n  [a, b].map { it + 1 }\nend\n",
        ),
        ("data.rb", "puts DATA.read\n__END__\nclass A\n"),
    ]);
    let (code, text) = rasp(dir.path(), &rubocop, &["fmt"]);
    assert_eq!(code, Some(0), "{text}");
    let (code, text) = rasp(dir.path(), &rubocop, &["fmt", "--check"]);
    assert_eq!(code, Some(0), "{text}");
}

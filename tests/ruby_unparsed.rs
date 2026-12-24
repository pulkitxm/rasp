use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
        .env("RAYON_NUM_THREADS", "1")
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
fn syntax_newer_than_the_version_of_the_project_is_formatted() {
    let Some(rubocop) = official() else {
        return;
    };
    let ugly = "def add(x)  =  x + 1\n\nputs add(1)\n";
    let gemspec =
        "Gem::Specification.new do |spec|\n  spec.required_ruby_version = '>= 2.0.0'\nend\n";
    let config = "AllCops:\n  TargetRubyVersion: 2.7\n";
    let engine = "AllCops:\n  ParserEngine: parser_whitequark\n";
    for (name, text) in [
        ("notes.txt", ""),
        (".ruby-version", "2.7.8\n"),
        ("a.gemspec", gemspec),
        (".rubocop.yml", config),
        (".rubocop.yml", engine),
    ] {
        let dir = project(&[("a.rb", ugly), ("old.rb", UGLY), (name, text)]);
        let (code, text) = rasp(dir.path(), &rubocop, &["fmt"]);
        assert_eq!(code, Some(0), "{name}: {text}");
        let read = |rel: &str| std::fs::read_to_string(dir.path().join(rel)).unwrap();
        assert_eq!(
            read("a.rb"),
            "def add(x) = x + 1\n\nputs add(1)\n",
            "{name}"
        );
        assert_eq!(read("old.rb"), NEAT, "{name}");
        let (code, text) = rasp(dir.path(), &rubocop, &["fmt", "--check"]);
        assert_eq!(code, Some(0), "{name}: {text}");
    }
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

const PROBE: &str = "module RuboCop
  module Cop
    module Layout
      class Probe < Base
        extend AutoCorrector

        def on_new_investigation
          raise LoadError, 'too new' if processed_source.path.end_with?('late.rb') && target_ruby_version > 3

          comment = processed_source.comments.find { |found| found.text == '# version' }
          return unless comment

          add_offense(comment, message: 'version') do |corrector|
            corrector.replace(comment, \"# #{target_ruby_version}\")
          end
        end
      end
    end
  end
end
";

#[test]
fn a_file_read_as_the_newest_ruby_leaves_the_version_of_the_next_file_alone() {
    let Some(rubocop) = official() else {
        return;
    };
    let config =
        "require: ./probe.rb\nAllCops:\n  TargetRubyVersion: 2.7\nLayout/Probe:\n  Enabled: true\n";
    let dir = project(&[
        (".rubocop.yml", config),
        ("probe.rb", PROBE),
        ("a.rb", "# version\ndef add(x)  =  x + 1\n"),
        ("b.rb", "# version\nx  =  1\n"),
        ("late.rb", "def add(x)  =  x + 1\n"),
        (
            "long.rb",
            &format!("X = /\n{}(\n/x\n", "  word\n".repeat(300)),
        ),
    ]);
    let (code, text) = rasp(dir.path(), &rubocop, &["fmt"]);
    assert_eq!(code, Some(2), "{text}");
    let read = |rel: &str| std::fs::read_to_string(dir.path().join(rel)).unwrap();
    let newest = read("a.rb");
    assert!(newest.ends_with("\ndef add(x) = x + 1\n"), "{newest}");
    assert!(!newest.starts_with("# 2.7\n"), "{newest}");
    assert_eq!(read("b.rb"), "# 2.7\nx = 1\n", "{text}");
    for name in ["late.rb", "long.rb"] {
        let told = text
            .lines()
            .find(|line| line.contains(&format!("failed {name}  Error: line ")))
            .unwrap_or_else(|| panic!("{name}: {text}"));
        assert!(told.len() < 500, "{name}: {told}");
    }
    assert!(!text.contains("too new"), "{text}");
    assert!(text.lines().count() < 20, "{text}");
}

#[test]
fn a_syntax_error_that_comes_from_the_encoding_says_so() {
    let Some(rubocop) = official() else {
        return;
    };
    let latin = "# encoding: iso-8859-1\nRANGE  = /[\\xe0-\\xff]/\n";
    let dir = project(&[
        ("latin.rb", latin),
        ("open.rb", "# encoding: utf-8\nclass A\n"),
        ("bytes.rb", "# encoding: ascii-8bit\nclass A\n"),
        ("unknown.rb", "# encoding: nothing\nclass A\n"),
    ]);
    let (code, text) = rasp(dir.path(), &rubocop, &["fmt", "--check"]);
    assert_eq!(code, Some(2), "{text}");
    let told = |name: &str| {
        text.lines()
            .find(|line| line.contains(&format!("failed {name}  Error: line ")))
            .unwrap_or_else(|| panic!("{name}: {text}"))
    };
    assert!(
        told("latin.rb").ends_with(" in UTF-8, not in iso-8859-1)"),
        "{text}"
    );
    assert!(!told("open.rb").contains("UTF-8"), "{text}");
    assert!(!told("bytes.rb").contains("UTF-8"), "{text}");
    assert!(
        text.contains("failed unknown.rb  Error: unknown encoding name"),
        "{text}"
    );
}

#[test]
fn piped_text_in_another_encoding_is_not_reported_as_formatted() {
    let Some(rubocop) = official() else {
        return;
    };
    let source = "# encoding: iso-8859-1\nputs  '\u{e9}'\n";
    let dir = project(&[(".rubocop.yml", "AllCops:\n  Exclude:\n    - left_out.rb\n")]);
    let pipe = |name: &str, source: &str, flags: &[&str]| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--stdin-filepath", name])
            .args(flags)
            .current_dir(dir.path())
            .env("RASP_RUBOCOP", &rubocop)
            .env("RASP_CACHE_DIR", dir.path().join(".git/cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(source.as_bytes()).unwrap();
        drop(stdin);
        child.wait_with_output().unwrap()
    };
    for flags in [&["--check"][..], &["-l"], &["--diff"], &[]] {
        let output = pipe("a.rb", source, flags);
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{flags:?}: {said}");
        assert!(
            said.contains("names the encoding iso-8859-1"),
            "{flags:?}: {said}"
        );
        assert!(output.stdout.is_empty(), "{flags:?}");
    }
    for (comment, code) in [
        ("# vim: set fileencoding=latin1 :", 2),
        ("# a\n# coding: sjis", 2),
        ("# coding: utf-8", 1),
        ("# Encoding: UTF8-MAC", 1),
        ("a = 1\n# decoding: words", 2),
        ("# a\n# b\n# coding: sjis", 1),
    ] {
        let output = pipe(
            "a.rb",
            &format!("{comment}\nputs  '\u{e9}'\n"),
            &["--check"],
        );
        let said = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{comment}: {said}");
    }
    let output = pipe("left_out.rb", source, &["--check"]);
    assert_eq!(output.status.code(), Some(0));
    let output = pipe("left_out.rb", source, &[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), source);
}

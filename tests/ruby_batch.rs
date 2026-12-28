use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/time_limit.rs"]
mod time_limit;

const UGLY: &str = "x  =  1\nputs  x\n";
const NEAT: &str = "x = 1\nputs x\n";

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

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, rubocop: &Path, args: &[&str]) -> String {
    run(command(root, args).env("RASP_RUBOCOP", rubocop))
}

fn built_in(root: &Path, args: &[&str]) -> String {
    run(command(root, args)
        .env_remove("RASP_RUBOCOP")
        .env("PATH", ""))
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("RASP_RUNNING", "a task\n")
        .env("RASP_NO_CACHE", "1")
        .env("RAYON_NUM_THREADS", "1")
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS");
    command
}

fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn alone(root: &Path, rubocop: &Path, rel: &str) -> String {
    let path = root.join(rel);
    let folder = path
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .find(|dir| dir.join(".rubocop.yml").is_file())
        .unwrap_or_else(|| path.parent().unwrap());
    let name = path.strip_prefix(folder).unwrap();
    let output = Command::new(rubocop)
        .args([
            "--fix-layout",
            "--force-exclusion",
            "--stderr",
            "--format=quiet",
        ])
        .arg("--stdin")
        .arg(Path::new(".").join(name))
        .current_dir(folder)
        .stdin(std::fs::File::open(&path).unwrap())
        .output()
        .unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .replace("\r\n", "\n")
}

fn assert_like_alone(root: &Path, rubocop: &Path, names: &[&str]) {
    let expected: Vec<String> = names
        .iter()
        .map(|name| alone(root, rubocop, name))
        .collect();
    assert!(expected.iter().any(|text| text == NEAT), "{expected:?}");
    let text = rasp(root, rubocop, &["fmt"]);
    for (name, expected) in names.iter().zip(expected) {
        assert_eq!(read(root, name), expected, "{name}\n{text}");
    }
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel))
        .unwrap()
        .replace("\r\n", "\n")
}

#[test]
fn folders_that_rubocop_excludes_by_default_are_formatted_in_a_batch() {
    let Some(rubocop) = official() else {
        return;
    };
    let names = [
        "a.rb",
        "lib/tmp/y.rb",
        "lib/y.rb",
        "tmp/deep/x.rb",
        "tmp/x.rb",
    ];
    let (_dir, root) = project(&names.map(|name| (name, UGLY)));
    assert_like_alone(&root, &rubocop, &names);
}

const PLUGIN: &str = "require 'lint_roller'

module Extra
  class Plugin < LintRoller::Plugin
    def about
      LintRoller::About.new(name: 'extra', version: '1', homepage: '', description: '')
    end

    def supported?(context)
      context.engine == :rubocop
    end

    def rules(_context)
      LintRoller::Rules.new(type: :path, config_format: :rubocop, value: File.join(__dir__, 'extra.yml'))
    end
  end
end
";

#[test]
fn folders_that_a_plugin_excludes_by_default_count_from_the_folder_of_the_project() {
    let Some(rubocop) = official() else {
        return;
    };
    let (dir, root) = project(&[
        ("extra.rb", PLUGIN),
        (
            "extra.yml",
            "AllCops:\n  Exclude:\n    - bin/*\n    - skipped.rb\nLayout/ExtraSpacing:\n  Exclude:\n    - db/*\n",
        ),
        ("a.rb", UGLY),
        ("bin/b.rb", UGLY),
        ("db/c.rb", UGLY),
        ("lib/skipped.rb", UGLY),
        ("lib/z.rb", UGLY),
    ]);
    let plugin = dir.path().join("extra.rb").display().to_string();
    let config = format!(
        "plugins:\n  - extra:\n      require_path: '{plugin}'\n      plugin_class_name: Extra::Plugin\n"
    );
    std::fs::write(root.join(".rubocop.yml"), config).unwrap();
    let names = ["a.rb", "bin/b.rb", "db/c.rb", "lib/skipped.rb", "lib/z.rb"];
    assert_like_alone(&root, &rubocop, &names);
}

const STUCK: &str = "module Stuck
  def run(paths)
    if File.exist?(File.join(File.dirname(paths.first), 'stuck'))
      File.write(File.join(__dir__, 'stuck.log'), \"stuck\\n\", mode: 'a')
      sleep 600
    end
    abort if File.exist?(File.join(File.dirname(paths.first), 'crash'))
    super
  end
end
RuboCop::Runner.prepend(Stuck)
";

fn stuck_project(marker: &str, limit: u64) -> (tempfile::TempDir, PathBuf) {
    let marker = format!("lib/m/{marker}");
    project(&[
        ("rasp.toml", &format!("[limits]\ntimeout = {limit}\n")),
        (".rubocop.yml", "require: ./stuck.rb\n"),
        ("stuck.rb", STUCK),
        ("lib/a/a.rb", UGLY),
        ("lib/b/b.rb", UGLY),
        ("lib/m/m.rb", UGLY),
        (&marker, ""),
        ("lib/x/x.rb", UGLY),
        ("lib/y/y.rb", UGLY),
        ("lib/z/z.rb", UGLY),
    ])
}

const AROUND: [&str; 5] = [
    "lib/a/a.rb",
    "lib/b/b.rb",
    "lib/x/x.rb",
    "lib/y/y.rb",
    "lib/z/z.rb",
];

#[test]
fn a_file_that_never_ends_costs_one_time_limit() {
    let Some(rubocop) = official() else {
        return;
    };
    let (limit, (_dir, root, text)) = time_limit::enough(
        2,
        |limit| {
            let (dir, root) = stuck_project("stuck", limit);
            let text = rasp(&root, &rubocop, &["fmt"]);
            (dir, root, text)
        },
        |(_, root, _), _| {
            AROUND.iter().any(|name| read(root, name) != NEAT)
                || std::fs::read_to_string(root.join("stuck.log"))
                    .ok()
                    .as_deref()
                    != Some("stuck\n")
        },
    );
    assert!(
        text.contains("failed lib/m/m.rb  rubocop")
            && text.contains(&format!("timed out after {limit}s")),
        "{text}"
    );
    assert_eq!(read(&root, "stuck.log"), "stuck\n", "{text}");
    assert_eq!(read(&root, "lib/m/m.rb"), UGLY);
    for name in AROUND {
        assert_eq!(read(&root, name), NEAT, "{name}\n{text}");
    }
}

#[test]
fn a_file_that_ends_rubocop_keeps_the_others_formatted() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = stuck_project("crash", 60);
    let text = rasp(&root, &rubocop, &["fmt"]);
    for name in AROUND {
        assert_eq!(read(&root, name), NEAT, "{name}\n{text}");
    }
}

#[test]
fn each_gem_of_a_repository_keeps_its_own_ruby_version() {
    let Some(rubocop) = official() else {
        return;
    };
    let gemspec = |ruby: &str| {
        format!("Gem::Specification.new do |s|\n  s.required_ruby_version = '>= {ruby}'\nend\n")
    };
    let short_hash = "def area(w, h)  =  { w:, h: }\n";
    let (_dir, root) = project(&[
        ("gems/a/a.gemspec", &gemspec("2.7")),
        ("gems/a/lib/a.rb", UGLY),
        ("gems/b/b.gemspec", &gemspec("3.2")),
        ("gems/b/lib/b.rb", short_hash),
        ("gems/b/lib/c.rb", UGLY),
    ]);
    let names = ["gems/a/lib/a.rb", "gems/b/lib/b.rb", "gems/b/lib/c.rb"];
    assert_like_alone(&root, &rubocop, &names);
    assert_ne!(read(&root, "gems/b/lib/b.rb"), short_hash);
}

#[test]
fn check_names_an_unreadable_file_only_when_rubocop_looks_at_it() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[(
        ".rubocop.yml",
        "AllCops:\n  Exclude:\n    - 'old code/**/*'\n",
    )]);
    let latin = b"# encoding: iso-8859-1\nx = '\xe9'\n";
    for name in ["old code/a.rb", "lib/a.rb"] {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, latin).unwrap();
    }
    let text = rasp(&root, &rubocop, &["fmt", "--check"]);
    assert!(
        text.contains("warning: lib/a.rb could not be read as UTF-8 text"),
        "{text}"
    );
    assert!(!text.contains("old code"), "{text}");
}

#[test]
fn a_file_that_waits_is_stopped_and_named() {
    let Some(rubocop) = official() else {
        return;
    };
    let run = |limit| {
        let limits = format!("[limits]\ntimeout = {limit}\n");
        let (_dir, root) = project(&[
            ("rasp.toml", &limits),
            (".rubocop.yml", "require: ./wait.rb\n"),
            (
                "wait.rb",
                "module Wait\n  def run(paths)\n    sleep if paths.first.end_with?('m.rb')\n    super\n  end\nend\nRuboCop::Runner.prepend(Wait)\n",
            ),
            ("a.rb", UGLY),
            ("m.rb", UGLY),
            ("z.rb", UGLY),
        ]);
        let text = rasp(&root, &rubocop, &["fmt"]);
        (text, ["a.rb", "m.rb", "z.rb"].map(|name| read(&root, name)))
    };
    let (limit, (text, files)) = time_limit::enough(6, run, |(text, files), _| {
        files[0] != NEAT || files[2] != NEAT || text.contains("of processor time")
    });
    let failed = format!("failed m.rb  rubocop timed out after {limit}s");
    assert!(text.contains(&failed), "{text}");
    assert_eq!(files, [NEAT, UGLY, NEAT], "{text}");
}

#[test]
fn a_file_with_a_syntax_error_fails_and_names_the_place() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        (".rubocop.yml", "AllCops:\n  TargetRubyVersion: 2.7\n"),
        ("start.rb", "def {{{\nx = 1\n"),
        ("middle.rb", "x  =  1\ndef {{{\ny = 2\n"),
        ("end.rb", "x  =  1\nputs(x\n"),
        ("fine.rb", UGLY),
        ("endless.rb", "def x = 1\n"),
        (
            "ascii.rb",
            "# encoding: US-ASCII\n# \u{e9}t\u{e9}\nputs  1\n",
        ),
        ("not/configured.rb", "def x = 1\n"),
        ("not/.rubocop.yml", "AllCops:\n  TargetRubyVersion: 3.3\n"),
    ]);
    for args in [&["fmt", "--check"][..], &["fmt"], &["fmt", "--no-config"]] {
        let text = rasp(&root, &rubocop, args);
        for name in ["start.rb", "middle.rb", "end.rb"] {
            assert!(
                text.contains(&format!("failed {name}  rubocop cannot parse it: ")),
                "{name}: {text}"
            );
        }
        assert!(text.contains("3 files could not be formatted"), "{text}");
        assert!(
            text.contains("warning: endless.rb is written for Ruby 3.0"),
            "{text}"
        );
        assert!(
            text.contains("warning: ascii.rb names another encoding than UTF-8"),
            "{text}"
        );
        assert!(!text.contains("configured.rb"), "{text}");
    }
    assert_eq!(read(&root, "fine.rb"), NEAT);
    assert_eq!(read(&root, "middle.rb"), "x  =  1\ndef {{{\ny = 2\n");
}

#[test]
fn options_of_the_project_do_not_change_what_is_formatted() {
    let Some(rubocop) = official() else {
        return;
    };
    let layout = "def a\n    1\nend\n";
    let broken = "def a(\n";
    for options in ["--parallel\n", "--format json\n", ""] {
        let (_dir, root) = project(&[("a.rb", layout), ("b.rb", broken), (".rubocop", options)]);
        let text = rasp(&root, &rubocop, &["fmt", "--check"]);
        assert!(
            text.contains("1 file needs formatting, 1 file could not be formatted"),
            "{options:?}: {text}"
        );
        for (name, wanted) in [("a.rb", Some("def a\n  1\nend\n")), ("b.rb", None)] {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(["fmt", "--stdin-filepath", name])
                .current_dir(&root)
                .env("RASP_RUNNING", "a task\n")
                .env("RASP_RUBOCOP", &rubocop)
                .env("RUBYOPT", "-W0")
                .stdin(std::fs::File::open(root.join(name)).unwrap())
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&output.stderr);
            let text = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
            match wanted {
                Some(wanted) => assert_eq!(text, wanted, "{options:?}: {said}"),
                None => assert_eq!(output.status.code(), Some(2), "{options:?}: {text}{said}"),
            }
        }
    }
}

#[test]
fn options_of_the_project_do_not_make_lint_stop_early_or_write() {
    let Some(rubocop) = official() else {
        return;
    };
    let layout = "x = 1\nputs  \"a\"\n";
    for options in [
        "--fail-fast\n",
        "-F\n",
        "-A\n",
        "'--autocorrect'\n",
        "--auto\\correct\n",
        "--\"autocorrect-all\"\n",
        "--auto-gen-config\n",
        "-x\n",
        "--display-only-fail-level-offenses\n--fail-level F\n",
    ] {
        let (_dir, root) = project(&[
            ("a.rb", layout),
            ("b.rb", "def f(\n"),
            (".rubocop", options),
        ]);
        let text = rasp(&root, &rubocop, &["lint"]);
        for rule in ["rubocop/Lint/Syntax", "rubocop/Layout/ExtraSpacing"] {
            assert!(text.contains(rule), "{options}: {rule}: {text}");
        }
        assert_eq!(read(&root, "a.rb"), layout, "{options}: {text}");
        assert!(!root.join(".rubocop_todo.yml").exists(), "{options}");
    }
}

#[test]
fn options_of_the_project_do_not_change_what_formatting_does() {
    let Some(rubocop) = official() else {
        return;
    };
    let source = "if x\n  puts  \"b\"\nend\n";
    for (options, is_followed) in [
        ("--display-only-correctable\n", true),
        ("--display-only-safe-correctable\n", true),
        ("--auto-gen-config\n", true),
        ("--auto-gen-config --exclude-limit 3\n", false),
        ("--regenerate-todo\n", true),
        ("--fail-fast\n", true),
        ("-A\n", true),
        ("--only Style\n", false),
    ] {
        for files in [&["a.rb"][..], &["a.rb", "b.rb"]] {
            let texts = files.iter().map(|name| (*name, source));
            let all: Vec<_> = texts.chain([(".rubocop", options)]).collect();
            let (_dir, root) = project(&all);
            let text = rasp(&root, &rubocop, &["fmt"]);
            assert!(text.contains("out of .rubocop"), "{options}: {text}");
            for name in files {
                assert_eq!(read(&root, name), source, "{options}: {text}");
            }
            let text = built_in(&root, &["fmt"]);
            let wanted = if is_followed {
                "if x\n  puts \"b\"\nend\n"
            } else {
                source
            };
            for name in files {
                assert_eq!(read(&root, name), wanted, "{options}: {text}");
            }
            assert!(!root.join(".rubocop_todo.yml").exists(), "{options}");
        }
    }
}

#[test]
fn a_change_of_the_options_of_the_project_is_noticed() {
    let Some(rubocop) = official() else {
        return;
    };
    let (_dir, root) = project(&[
        ("a.rb", "if x\n  puts  1\nend\n"),
        (".rubocop", "--except Layout\n"),
    ]);
    let cache = tempfile::tempdir().unwrap();
    let check = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--check"])
            .current_dir(&root)
            .env("RASP_RUNNING", "a task\n")
            .env("RASP_RUBOCOP", &rubocop)
            .env("RASP_CACHE_DIR", cache.path())
            .env_remove("RASP_NO_CACHE")
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let text = check();
    assert!(!text.contains("would reformat"), "{text}");
    std::fs::remove_file(root.join(".rubocop")).unwrap();
    let text = check();
    assert!(text.contains("would reformat a.rb"), "{text}");
}

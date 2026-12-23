use std::path::{Path, PathBuf};
use std::process::Command;

type Files<'a> = &'a [(&'a str, &'a str)];

const QUIET: &str = "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\nLayout/EndOfLine:\n  Enabled: false\n";
const UGLY: &str = "# frozen_string_literal: true\n\nx  =  1\nputs  x\n";
const NEAT: &str = "# frozen_string_literal: true\n\nx = 1\nputs x\n";
const SOURCES: Files<'_> = &[
    ("a.rb", UGLY),
    ("no newline.rb", "x  =  1"),
    ("empty.rb", ""),
    ("crlf.rb", "x  =  1\r\nputs  x\r\n"),
    ("mark.rb", "\u{feff}x  =  1\n"),
    ("bytes.rb", "x  =  '\u{e9}\u{1f600}'  \n"),
    ("two words/b.rb", "def  f\nx   = 1\n  x\nend\n"),
    ("told.rb", "x  =  1 # rubocop:disable GraphQL/Foo\n"),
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

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
    rubocop: PathBuf,
}

struct Shown {
    text: String,
    code: Option<i32>,
}

impl Project {
    fn new(files: &[Files<'_>]) -> Option<Self> {
        let rubocop = official()?;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("a project");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (rel, text) in files.concat() {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Some(Self {
            _dir: dir,
            root,
            rubocop,
        })
    }

    fn rasp(&self, args: &[&str]) -> Shown {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("RASP_RUBOCOP", &self.rubocop)
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .env_remove("BUNDLE_GEMFILE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let text = [&output.stdout, &output.stderr]
            .map(|part| String::from_utf8_lossy(part))
            .concat();
        Shown {
            text,
            code: output.status.code(),
        }
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn sources(&self) -> Vec<String> {
        SOURCES.iter().map(|(rel, _)| self.read(rel)).collect()
    }
}

fn with(config: &str) -> Option<Project> {
    Project::new(&[&[(".rubocop.yml", config)], SOURCES])
}

fn as_written() -> Vec<String> {
    SOURCES.iter().map(|(_, text)| (*text).to_owned()).collect()
}

#[test]
fn a_missing_plugin_that_leaves_the_layout_alone_does_not_stop_fmt() {
    let Some(plain) = with(QUIET) else {
        return;
    };
    let shown = plain.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(0), "{}", shown.text);
    let expected = plain.sources();
    assert_eq!(expected[0], NEAT);
    assert_ne!(expected, as_written());
    for config in [
        "plugins: rubocop-graphql\n",
        "require:\n  - rubocop-graphql\n  - rubocop-sequel\n",
        "GraphQL/Foo:\n  Enabled: true\nplugins:\n  - rubocop-graphql\n  - rubocop-rails\n",
    ] {
        let project = with(&format!("{config}{QUIET}")).unwrap();
        let shown = project.rasp(&["fmt", "--check", "."]);
        assert_eq!(shown.code, Some(1), "{config}{}", shown.text);
        assert!(
            !shown.text.contains("could not be formatted"),
            "{}",
            shown.text
        );
        assert_eq!(project.sources(), as_written());
        let shown = project.rasp(&["fmt", "."]);
        assert_eq!(shown.code, Some(0), "{config}{}", shown.text);
        assert_eq!(project.sources(), expected, "{config}");
        let again = project.rasp(&["fmt", "--check", "."]);
        assert_eq!(again.code, Some(0), "{config}{}", again.text);
    }
}

#[test]
fn a_missing_gem_that_can_change_the_layout_leaves_every_file_and_counts_them() {
    let count = SOURCES.len();
    for (config, gem) in [
        (
            "inherit_gem:\n  rubocop-no-such-style: rubocop.yml\n",
            "rubocop-no-such-style",
        ),
        ("plugins: rubocop-no-such-style\n", "rubocop-no-such-style"),
        (
            "plugins:\n  - rubocop-graphql\n  - rubocop-sorbet\n",
            "rubocop-graphql rubocop-sorbet",
        ),
    ] {
        let Some(project) = with(&format!("{config}{QUIET}")) else {
            return;
        };
        for args in [["fmt", "--check", "."].as_slice(), &["fmt", "."]] {
            let shown = project.rasp(args);
            assert_eq!(shown.code, Some(2), "{}", shown.text);
            for wanted in [
                "failed .rubocop.yml",
                "did not load and can change the layout",
                &format!("run `gem install {gem}`"),
                &format!("{count} files could not be formatted"),
            ] {
                assert!(
                    shown.text.contains(wanted),
                    "no {wanted:?} in {}",
                    shown.text
                );
            }
            assert_eq!(project.sources(), as_written());
        }
    }
}

#[test]
fn a_config_that_rubocop_refuses_for_another_reason_is_not_bypassed_by_fmt() {
    for (config, told) in [
        (
            "plugins: rubocop-graphql\nStyle/NoSuchCop:\n  Enabled: true\n",
            "rubocop-graphql",
        ),
        ("GraphQL/Foo:\n  Enabled: true\n", "GraphQL/Foo"),
    ] {
        let Some(project) = with(&format!("{config}{QUIET}")) else {
            return;
        };
        let shown = project.rasp(&["fmt", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        assert!(shown.text.contains(told), "{}", shown.text);
        assert_eq!(project.sources(), as_written());
    }
}

#[test]
fn a_missing_plugin_of_one_folder_changes_nothing_in_the_others() {
    let schema = "db/schema.rb";
    let rails = format!("plugins: rubocop-rails\n{QUIET}");
    let style = format!("plugins: rubocop-no-such-style\n{QUIET}");
    let Some(project) = Project::new(&[&[
        (".rubocop.yml", QUIET),
        ("Gemfile", ""),
        (schema, UGLY),
        ("a.rb", UGLY),
        ("rails/.rubocop.yml", &rails),
        ("rails/Gemfile", ""),
        ("rails/db/schema.rb", UGLY),
        ("rails/bin/tool.rb", UGLY),
        ("rails/a.rb", UGLY),
        ("style/.rubocop.yml", &style),
        ("style/Gemfile", ""),
        ("style/a.rb", UGLY),
        ("style/b.rb", UGLY),
    ]]) else {
        return;
    };
    let shown = project.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    assert!(
        shown.text.contains("3 files could not be formatted"),
        "{}",
        shown.text
    );
    for rel in [schema, "a.rb", "rails/a.rb"] {
        assert_eq!(project.read(rel), NEAT, "{rel} {}", shown.text);
    }
    for rel in [
        "rails/db/schema.rb",
        "rails/bin/tool.rb",
        "style/a.rb",
        "style/b.rb",
    ] {
        assert_eq!(project.read(rel), UGLY, "{rel} {}", shown.text);
    }
}

#[test]
fn fix_applies_the_cops_that_ran_and_no_others() {
    let source = "# frozen_string_literal: true\n\nx  =  1 # rubocop:disable GraphQL/Foo\nputs \"a\"\nputs format('%{a}', a: x) # rubocop:disable Lint/Void\n";
    let fixed = "# frozen_string_literal: true\n\nx = 1 # rubocop:disable GraphQL/Foo\nputs 'a'\nputs format('%<a>s', a: x) # rubocop:disable Lint/Void\n";
    let kept = fixed.replace("%<a>s", "%{a}");
    for (config, expected, told) in [
        (
            "plugins: rubocop-graphql\n",
            fixed,
            "3 files were not checked by its cops",
        ),
        (
            "plugins: rubocop-rails\n",
            &kept,
            "3 files were not checked by its cops",
        ),
        (
            "plugins: rubocop-no-such-style\n",
            source,
            "only the syntax of 3 files was checked",
        ),
    ] {
        let Some(project) = Project::new(&[&[
            (".rubocop.yml", &format!("{config}{QUIET}")),
            ("a.rb", source),
            ("db/schema.rb", UGLY),
            ("sub dir/b.rb", source),
            ("z.rb", "# frozen_string_literal: true\n"),
        ]]) else {
            return;
        };
        let told = if config.contains("rails") {
            told.to_owned()
        } else {
            told.replace('3', "4")
        };
        let shown = project.rasp(&["lint", "--fix", "."]);
        assert_eq!(shown.code, Some(1), "{config}{}", shown.text);
        assert!(shown.text.contains(&told), "{config}{}", shown.text);
        for rel in ["a.rb", "sub dir/b.rb"] {
            assert_eq!(project.read(rel), expected, "{config}{}", shown.text);
        }
        let schema = if config.contains("graphql") {
            NEAT
        } else {
            UGLY
        };
        assert_eq!(project.read("db/schema.rb"), schema, "{config}");
        drop(project.rasp(&["lint", "--fix", "."]));
        assert_eq!(project.read("a.rb"), expected, "{config}");
    }
}

#[test]
fn a_file_from_standard_input_is_formatted_without_a_missing_plugin() {
    use std::io::Write as _;
    let Some(project) = with(&format!("plugins: rubocop-graphql\n{QUIET}")) else {
        return;
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "a.rb"])
        .current_dir(&project.root)
        .env("RASP_RUBOCOP", Path::new(&project.rubocop))
        .env_remove("BUNDLE_GEMFILE")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(UGLY.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), NEAT);
    assert_eq!(output.status.code(), Some(0));
}

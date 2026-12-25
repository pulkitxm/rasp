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

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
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

impl Shown {
    fn of(command: &mut Command) -> Self {
        let output = command.output().unwrap();
        let text = [&output.stdout, &output.stderr]
            .map(|part| String::from_utf8_lossy(part))
            .concat();
        Self {
            text,
            code: output.status.code(),
        }
    }
}

impl Project {
    fn new(files: &[Files<'_>]) -> Option<Self> {
        let rubocop = official()?;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("a project");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for (rel, text) in files.concat() {
            write(&root.join(rel), text);
        }
        Some(Self {
            _dir: dir,
            root,
            rubocop,
        })
    }

    fn rasp(&self, args: &[&str]) -> Shown {
        self.rasp_with(args, &[])
    }

    fn rasp_with(&self, args: &[&str], variables: &[(&str, &str)]) -> Shown {
        let mut command = self.command(args);
        Shown::of(
            command
                .env("RASP_RUBOCOP", &self.rubocop)
                .envs(variables.iter().copied()),
        )
    }

    fn rasp_with_rubocop_on_path(&self, args: &[&str]) -> Shown {
        let mut paths = vec![self.rubocop.parent().unwrap().to_path_buf()];
        paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let paths = std::env::join_paths(paths).unwrap();
        let mut command = self.command(args);
        Shown::of(command.env("PATH", paths).env_remove("RASP_RUBOCOP"))
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .env("RAYON_NUM_THREADS", "1")
            .env_remove("BUNDLE_GEMFILE")
            .env_remove("GITHUB_ACTIONS");
        command
    }

    fn piped(&self, args: &[&str], text: &str) -> Shown {
        use std::io::Write as _;

        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(args)
            .current_dir(&self.root)
            .env("RASP_RUBOCOP", &self.rubocop)
            .env("NO_COLOR", "1")
            .env("RAYON_NUM_THREADS", "1")
            .env_remove("BUNDLE_GEMFILE")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(text.as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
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
        "plugins: rubocop-md\nLayout/LineLength:\n  Enabled: false\n",
        "require: rubocop-rspec\nCapybara/FeatureMethods:\n  Enabled: true\n",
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

const OTHER_CONFIGS: [(&str, &str); 3] = [
    (
        "inherit_gem:\n  rubocop-no-such-style: rubocop.yml\n",
        "rubocop-no-such-style",
    ),
    (
        "plugins: rubocop-md\nLayout/LineLength:\n  Enabled: true\n",
        "rubocop-md",
    ),
    ("RSpec/Focus:\n  Enabled: true\n", "rubocop-rspec"),
];

#[test]
fn a_config_that_an_option_names_is_asked_about_missing_gems() {
    for (config, gem) in OTHER_CONFIGS {
        let other = format!("{config}{QUIET}");
        let named = "--config other.yml\n";
        for (dotfile, variables) in [
            (named, [("RASP_NO_CACHE", "1")]),
            ("", [("RUBOCOP_OPTS", "-c other.yml")]),
        ] {
            let Some(project) = Project::new(&[
                &[
                    (".rubocop.yml", QUIET),
                    ("other.yml", &other),
                    (".rubocop", dotfile),
                ],
                SOURCES,
            ]) else {
                return;
            };
            let shown = project.rasp_with(&["fmt", "."], &variables);
            assert_eq!(shown.code, Some(2), "{config}{dotfile}{}", shown.text);
            assert!(shown.text.contains(gem), "{}", shown.text);
            assert_eq!(project.sources(), as_written(), "{config}{dotfile}");
        }
        let project = Project::new(&[&[
            (".rubocop.yml", QUIET),
            ("other.yml", &other),
            (".rubocop", named),
        ]])
        .unwrap();
        let shown = project.piped(&["fmt", "--stdin-filename", "a.rb"], UGLY);
        assert_eq!(shown.code, Some(2), "{config}{}", shown.text);
    }
}

#[test]
fn an_option_that_asks_for_corrections_never_makes_lint_write() {
    for option in [
        "-a",
        "-A",
        "-x",
        "--autocorrect",
        "--autocorrect-all",
        "--fix-layout",
    ] {
        for (dotfile, variable) in [(option, ""), ("", option)] {
            for config in ["", "plugins: rubocop-graphql\n"] {
                let config = format!("{config}{QUIET}");
                let Some(project) =
                    Project::new(&[&[(".rubocop.yml", &config), (".rubocop", dotfile)], SOURCES])
                else {
                    return;
                };
                let shown = project.rasp_with(&["lint", "."], &[("RUBOCOP_OPTS", variable)]);
                assert_eq!(project.sources(), as_written(), "{option}{}", shown.text);
                assert!(
                    shown.text.contains("Layout/SpaceAroundOperators"),
                    "{option}{}",
                    shown.text
                );
            }
        }
    }
}

#[test]
fn an_option_that_changes_what_rubocop_does_leaves_fmt_and_fix_as_they_are() {
    for (option, runs) in [
        ("-A", false),
        ("--diff", true),
        ("-L", false),
        ("--disable-uncorrectable", false),
        ("--display-only-correctable", false),
        ("--display-only-safe-correctable", false),
    ] {
        for command in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
            let Some(project) = Project::new(&[&[
                (".rubocop.yml", QUIET),
                ("a.rb", UGLY),
                (".rubocop", option),
            ]]) else {
                return;
            };
            let shown = project.rasp(command);
            let (code, text) = if runs { (0, NEAT) } else { (2, UGLY) };
            assert_eq!(shown.code, Some(code), "{option} {command:?}{}", shown.text);
            let is_named = shown.text.contains("rasp does not run with");
            assert_eq!(is_named, !runs, "{option}");
            assert_eq!(project.read("a.rb"), text, "{option} {command:?}");
            write(&project.root.join("a.rb"), UGLY);
            let shown = project.rasp_with_rubocop_on_path(command);
            assert_eq!(shown.code, Some(0), "{option} {command:?}{}", shown.text);
            assert_eq!(project.read("a.rb"), NEAT, "{option} {command:?}");
        }
    }
}

#[test]
fn a_named_cop_that_is_not_about_layout_never_runs_in_fmt() {
    for option in [
        "--only Style/StringLiterals",
        "--only Style/StringLiterals,Layout/ExtraSpacing",
        "--only Layout/EmptyLines",
    ] {
        let Some(project) = Project::new(&[&[
            (".rubocop.yml", QUIET),
            ("a.rb", "p  \"a\"\n"),
            (".rubocop", option),
        ]]) else {
            return;
        };
        for shown in [
            project.rasp(&["fmt", "."]),
            project.rasp_with_rubocop_on_path(&["fmt", "."]),
        ] {
            assert_eq!(shown.code, Some(2), "{option}{}", shown.text);
            assert!(shown.text.contains("--only"), "{option}{}", shown.text);
            assert_eq!(project.read("a.rb"), "p  \"a\"\n", "{option}");
        }
    }
}

const ACCEPTS: (&str, &str) = ("rasp.toml", "[ruby]\nallow_unfollowed_settings = true\n");

#[test]
fn a_run_that_dies_keeps_its_findings_and_the_built_in_cops_read_the_rest() {
    let config = format!("require: ./die.rb\n{QUIET}");
    let die = "module RuboCop
  module Cop
    module My
      class Die < Base
        MSG = 'found'
        def on_send(node)
          raise Interrupt if node.method?(:die)

          add_offense(node) if node.method?(:found)
        end
      end
    end
  end
end
RuboCop::Runner.prepend(Module.new do
  def inspect_files(files)
    @options[:parallel] = false
    super
  end
end)
";
    let files = [
        (".rubocop.yml", &*config),
        ("die.rb", die),
        ("a.rb", "found(1)\n"),
        ("b.rb", "die(1)  \n"),
        ("c.rb", "puts 1  \n"),
    ];
    for more in [&[][..], &[ACCEPTS]] {
        let Some(project) = Project::new(&[&files, more]) else {
            return;
        };
        let shown = project.rasp_with_rubocop_on_path(&["lint", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        for told in [
            "RuboCop stopped after 1 of 4 files",
            "rubocop/My/Die",
            "Layout/TrailingWhitespace",
            "b.rb",
            "c.rb",
        ] {
            assert!(shown.text.contains(told), "{told}: {}", shown.text);
        }
    }
}

#[test]
fn fmt_names_every_file_that_does_not_parse_beside_a_missing_plugin() {
    let config = format!("plugins: rubocop-graphql\n{QUIET}");
    let Some(project) = Project::new(&[&[
        (".rubocop.yml", &config),
        ("a.rb", UGLY),
        ("bad.rb", "def a(\n"),
        ("worse.rb", "x = = 1\n"),
    ]]) else {
        return;
    };
    let shown = project.rasp_with_rubocop_on_path(&["fmt", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    for told in ["failed bad.rb", "failed worse.rb", "cannot parse it"] {
        assert!(shown.text.contains(told), "{told}: {}", shown.text);
    }
    assert_eq!(project.read("a.rb"), NEAT);
}

#[test]
fn an_accepted_gap_leaves_no_finding_that_fix_cannot_reach() {
    let config = format!("plugins: rubocop-graphql\n{QUIET}");
    let text = "# frozen_string_literal: true\n\n# rubocop:disable Style/AndOr\nputs  1\n# rubocop:enable Style/AndOr\n";
    let Some(project) = Project::new(&[&[(".rubocop.yml", &config), ("a.rb", text), ACCEPTS]])
    else {
        return;
    };
    let shown = project.rasp_with_rubocop_on_path(&["lint", "--fix", "."]);
    assert_eq!(shown.code, Some(0), "{}", shown.text);
    assert!(!project.read("a.rb").contains("rubocop:"));
    assert!(project.read("a.rb").contains("puts 1\n"));
}

#[test]
fn the_built_in_cops_take_over_only_when_the_gap_is_accepted() {
    let config = format!("plugins: rubocop-graphql\n{QUIET}");
    let Some(project) = with(&config) else {
        return;
    };
    let layout = "rubocop/Layout/SpaceAroundOperators";
    let shown = project.rasp_with_rubocop_on_path(&["lint", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    for told in [
        "rubocop-graphql did not load, so ",
        "gem install rubocop-graphql",
        layout,
    ] {
        assert!(shown.text.contains(told), "{told}: {}", shown.text);
    }
    write(&project.root.join(ACCEPTS.0), ACCEPTS.1);
    let shown = project.rasp_with_rubocop_on_path(&["lint", "."]);
    assert_eq!(shown.code, Some(1), "{}", shown.text);
    assert!(!shown.text.contains("did not load"), "{}", shown.text);
    for told in ["allow_unfollowed_settings accepts that", layout] {
        assert!(shown.text.contains(told), "{told}: {}", shown.text);
    }
}

#[test]
fn no_option_of_a_project_makes_rasp_write_another_file() {
    for option in [
        "--auto-gen-config",
        "--auto-gen-config --exclude-limit 5 --no-offense-counts",
        "--regenerate-todo",
        "--init",
        "-f progress --out x.txt",
        "-o x.txt",
        "\\-A",
    ] {
        for command in ["lint", "fmt"] {
            let Some(project) = Project::new(&[&[
                (".rubocop.yml", QUIET),
                ("a.rb", UGLY),
                (".rubocop", option),
            ]]) else {
                return;
            };
            let shown = project.rasp(&[command, "."]);
            let mut names: Vec<_> = std::fs::read_dir(&project.root)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            let wanted = [".git", ".rubocop", ".rubocop.yml", "a.rb"];
            assert_eq!(names, wanted, "{command} {option}{}", shown.text);
            assert_eq!(project.read(".rubocop.yml"), QUIET, "{command} {option}");
            if command == "lint" {
                assert_eq!(project.read("a.rb"), UGLY, "{option}");
            }
        }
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
            "rubocop-sorbet",
        ),
        ("plugins: rubocop-md\n", "rubocop-md"),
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
            "Style/NoSuchCop",
        ),
        (
            "GraphQL/Foo:\n  Enabled: true\n",
            "sets cops of rubocop-graphql; list rubocop-graphql under `plugins`",
        ),
        (
            "plugins: rubocop-rake\nSorbet/TrueSigil:\n  Enabled: true\n",
            "list rubocop-sorbet under `plugins`",
        ),
        (
            "plugins: rubocop-sequel\nMinitest/Foo:\n  Enabled: true\n",
            "list rubocop-minitest under `plugins`",
        ),
        (
            "plugins: rubocop-rspec\nCapybara/FeatureMethods:\n  Enabled: true\n",
            "list rubocop-capybara under `plugins`",
        ),
    ] {
        let Some(project) = with(&format!("{config}{QUIET}")) else {
            return;
        };
        let shown = project.rasp(&["fmt", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        assert!(shown.text.contains(told), "{}", shown.text);
        assert!(!shown.text.contains("change the layout"), "{}", shown.text);
        assert_eq!(project.sources(), as_written());
        drop(project.rasp(&["lint", "--fix", "."]));
        assert_eq!(project.sources(), as_written());
    }
}

#[test]
fn a_shared_config_of_a_missing_plugin_is_not_taken_for_its_cops() {
    for keys in [
        "inherit_gem:\n  rubocop-rake: config/style.yml\n",
        "plugins: rubocop-rake\ninherit_gem:\n  rubocop-rake: config/style.yml\n",
    ] {
        let Some(project) = with(&format!("{keys}{QUIET}")) else {
            return;
        };
        let shown = project.rasp(&["fmt", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        assert!(shown.text.contains("change the layout"), "{}", shown.text);
        let shown = project.rasp(&["lint", "--fix", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        assert!(
            shown
                .text
                .contains("only the syntax of 8 files was checked"),
            "{}",
            shown.text
        );
        assert!(!shown.text.contains("rubocop/"), "{}", shown.text);
        assert_eq!(project.sources(), as_written());
    }
}

#[test]
fn a_core_cop_that_a_missing_plugin_patches_neither_reports_nor_fixes() {
    let source = "# frozen_string_literal: true\n\nA = T.type_alias { Integer }\n";
    let strict = "Style/MutableConstant:\n  EnforcedStyle: strict\n  SafeAutoCorrect: true\n";
    for (plugin, runs) in [("rubocop-sorbet", false), ("rubocop-graphql", true)] {
        let config = format!("plugins: {plugin}\n{QUIET}{strict}");
        let Some(project) = Project::new(&[&[(".rubocop.yml", &config), ("a.rb", source)]]) else {
            return;
        };
        let shown = project.rasp(&["lint", "."]);
        let told = shown.text.contains("rubocop/Style/MutableConstant");
        assert_eq!(told, runs, "{}", shown.text);
        drop(project.rasp(&["lint", "--fix", "."]));
        assert_eq!(project.read("a.rb") != source, runs, "{plugin}");
    }
}

#[test]
fn a_file_older_than_the_schema_that_rubocop_rails_assumes_is_left_alone() {
    let old = "db/migrate/00000000000001_enable.rb";
    let new = "db/migrate/20260101000000_create.rb";
    let config = format!("plugins: rubocop-rails\n{QUIET}");
    for args in [["fmt", "."].as_slice(), &["lint", "--fix", "."]] {
        let Some(project) = Project::new(&[&[(".rubocop.yml", &config), (old, UGLY), (new, UGLY)]])
        else {
            return;
        };
        let shown = project.rasp(args);
        assert_eq!(project.read(old), UGLY, "{args:?} {}", shown.text);
        assert_eq!(project.read(new), NEAT, "{args:?} {}", shown.text);
    }
}

#[test]
fn a_file_that_takes_too_long_without_the_plugin_stops_no_other_file() {
    let slow = "module Slow\n  def on_new_investigation\n    sleep if processed_source.path.end_with?('c.rb')\n    super\n  end\nend\nRuboCop::Cop::Layout::TrailingWhitespace.prepend(Slow)\n";
    let config = format!("plugins: rubocop-graphql\nrequire: ./slow.rb\n{QUIET}");
    let names = ["a.rb", "b.rb", "c.rb", "d.rb", "e.rb"];
    let Some(project) = Project::new(&[
        &[
            (".rubocop.yml", &config),
            ("slow.rb", slow),
            ("rasp.toml", "[limits]\ntimeout = 20\n"),
        ],
        &names.map(|name| (name, UGLY)),
    ]) else {
        return;
    };
    let shown = project.rasp(&["fmt", "."]);
    for name in names {
        let expected = if name == "c.rb" { UGLY } else { NEAT };
        assert_eq!(project.read(name), expected, "{name} {}", shown.text);
    }
    assert!(!shown.text.contains("change the layout"), "{}", shown.text);
    assert!(shown.text.contains("c.rb"), "{}", shown.text);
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
            "4 files were not checked by its cops",
        ),
        (
            "plugins: rubocop-rails\n",
            &kept,
            "3 files were not checked by its cops",
        ),
        (
            "plugins: rubocop-no-such-style\n",
            source,
            "only the syntax of 4 files was checked",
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
        let shown = project.rasp(&["lint", "--fix", "."]);
        assert_eq!(shown.code, Some(2), "{config}{}", shown.text);
        assert!(shown.text.contains(told), "{config}{}", shown.text);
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
    let config = format!("plugins: rubocop-graphql\n{QUIET}");
    let home = tempfile::tempdir().unwrap();
    write(&home.path().join(".rubocop.yml"), &config);
    for files in [[(".rubocop.yml", config.as_str())].as_slice(), &[]] {
        let Some(project) = Project::new(&[files]) else {
            return;
        };
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--stdin-filepath", "a.rb"])
            .current_dir(&project.root)
            .env("RASP_RUBOCOP", &project.rubocop)
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env_remove("BUNDLE_GEMFILE")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(UGLY.as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), NEAT, "{files:?}");
        assert_eq!(output.status.code(), Some(0), "{files:?}");
    }
}

#[test]
fn a_file_that_kills_rubocop_is_the_only_one_that_fails() {
    let config = format!(
        "plugins: rubocop-md\nrequire: ./boom.rb\n{QUIET}Layout/LineLength:\n  Enabled: false\n"
    );
    let boom = "module Boom\n  def on_new_investigation\n    raise NotImplementedError if processed_source.path.end_with?(ENV.fetch('BOOM'))\n    super\n  end\nend\nRuboCop::Cop::Layout::TrailingWhitespace.prepend(Boom)\n";
    let names: Vec<String> = (10..70).map(|index| format!("f{index}.rb")).collect();
    for bad in ["f10.rb", "f69.rb"] {
        let sources: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), UGLY)).collect();
        let boom = boom.replace("ENV.fetch('BOOM')", &format!("'{bad}'"));
        let Some(project) =
            Project::new(&[&[(".rubocop.yml", &config), ("boom.rb", &boom)], &sources])
        else {
            return;
        };
        let shown = project.rasp(&["fmt", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        assert!(shown.text.contains(bad), "{}", shown.text);
        assert!(!shown.text.contains("change the layout"), "{}", shown.text);
        for name in &names {
            let expected = if name == bad { UGLY } else { NEAT };
            assert_eq!(project.read(name), expected, "{name} {}", shown.text);
        }
    }
}

#[test]
fn a_file_of_the_project_that_needs_a_missing_gem_names_that_gem() {
    let config = format!("require: ./cop.rb\n{QUIET}");
    let Some(project) = Project::new(&[&[
        (".rubocop.yml", &config),
        ("cop.rb", "require 'no_such_gem/cops'\n"),
        ("a.rb", UGLY),
    ]]) else {
        return;
    };
    for args in [["fmt", "."], ["lint", "."]] {
        let shown = project.rasp(&args);
        let told = "./cop.rb (cannot load such file -- no_such_gem/cops) did not load";
        assert!(shown.text.contains(told), "{}", shown.text);
        assert_ne!(shown.code, Some(0), "{}", shown.text);
        assert_eq!(project.read("a.rb"), UGLY);
    }
}

#[test]
fn a_file_that_the_config_excludes_does_not_fail_for_a_missing_gem() {
    let config = format!("inherit_gem:\n  rubocop-no-such-style: rubocop.yml\n{QUIET}")
        .replace("AllCops:\n", "AllCops:\n  Exclude:\n    - vendored/**/*\n");
    let Some(project) = Project::new(&[&[
        (".rubocop.yml", &config),
        ("a.rb", UGLY),
        ("vendored/b.rb", UGLY),
        ("vendored/c.rb", UGLY),
    ]]) else {
        return;
    };
    let shown = project.rasp(&["fmt", "."]);
    assert!(
        shown.text.contains("1 file could not be formatted"),
        "{}",
        shown.text
    );
    let shown = project.rasp(&["fmt", "vendored/b.rb"]);
    assert_eq!(shown.code, Some(0), "{}", shown.text);
    assert_eq!(project.read("vendored/b.rb"), UGLY);
}

#[test]
fn new_syntax_is_no_error_when_the_missing_style_may_set_the_ruby_version() {
    const NEW: &str = "def twice(value:) = [value, value]\n";
    let style = format!("inherit_gem:\n  company-style: rubocop.yml\n{QUIET}");
    let own = style.replace("AllCops:\n", "AllCops:\n  TargetRubyVersion: 2.7\n");
    for (config, version, wanted) in [
        (&style, None, false),
        (&own, None, true),
        (&style, Some("2.7.8\n"), true),
        (&style, Some("3.3.0\n"), false),
    ] {
        let Some(project) = Project::new(&[&[
            (".rubocop.yml", config),
            ("new.rb", NEW),
            ("old.rb", "x = [1, 2].map { |x| x + 1 }\n"),
            ("broken.rb", "def f(\n"),
        ]]) else {
            return;
        };
        if let Some(version) = version {
            write(&project.root.join(".ruby-version"), version);
        }
        let shown = project.rasp(&["lint", "--output-format", "json", "."]);
        let of = |name: &str| shown.text.contains(&format!("\"{name}\""));
        assert_eq!(of("new.rb"), wanted, "{version:?} {}", shown.text);
        assert!(of("broken.rb") && !of("old.rb"), "{}", shown.text);
        assert!(
            shown.text.contains("\"severity\": \"warn\""),
            "{}",
            shown.text
        );
        assert!(
            !shown.text.contains("\"severity\": \"error\""),
            "{}",
            shown.text
        );
        assert!(
            shown
                .text
                .contains("only the syntax of 3 files was checked"),
            "{}",
            shown.text
        );
        assert_eq!(shown.code, Some(2), "{}", shown.text);
    }
}

#[test]
fn a_fix_that_fails_is_told_beside_the_missing_plugin() {
    let config = format!("plugins: rubocop-graphql\nrequire: ./stop.rb\n{QUIET}");
    let stop = "if ARGV.include?('--autocorrect')\n  warn 'no fixes today'\n  exit!(3)\nend\n";
    let Some(project) =
        Project::new(&[&[(".rubocop.yml", &config), ("stop.rb", stop), ("a.rb", UGLY)]])
    else {
        return;
    };
    let shown = project.rasp(&["lint", "--fix", "."]);
    for told in [
        "rubocop-graphql did not load",
        "rubocop could not fix its files",
        "no fixes today",
    ] {
        assert!(shown.text.contains(told), "{told}\n{}", shown.text);
    }
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    assert_eq!(project.read("a.rb"), UGLY);
}

#[test]
fn a_config_that_stops_both_lint_and_fix_is_told_once() {
    let config = format!("{QUIET}Metrics/LineLength:\n  Max: 100\n");
    let Some(project) = Project::new(&[&[(".rubocop.yml", &config), ("a.rb", UGLY)]]) else {
        return;
    };
    let shown = project.rasp(&["lint", "--fix", "."]);
    let told = shown.text.matches("has been moved to").count();
    assert_eq!(told, 1, "{}", shown.text);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
}

#[test]
fn a_plugin_that_is_there_but_does_not_load_gives_no_install_command() {
    for (body, reason) in [
        ("require 'acme_core'\n", "acme_core"),
        ("raise 'no luck today'\n", "no luck today"),
    ] {
        let config =
            format!("require:\n  - ./path.rb\n  - rubocop-graphql\n  - rubocop-acme\n{QUIET}");
        let Some(project) = Project::new(&[&[
            (".rubocop.yml", &config),
            ("path.rb", "$LOAD_PATH.unshift(File.join(__dir__, 'lib'))\n"),
            ("lib/rubocop-acme.rb", body),
            ("a.rb", UGLY),
        ]]) else {
            return;
        };
        for args in [["lint", "."], ["fmt", "."]] {
            let shown = project.rasp(&args);
            assert!(shown.text.contains(reason), "{}", shown.text);
            assert!(
                shown.text.contains("run `gem install rubocop-graphql`"),
                "{}",
                shown.text
            );
        }
        assert_eq!(project.read("a.rb"), UGLY);
    }
}

#[test]
fn a_file_of_a_plugin_is_not_taken_for_a_gem() {
    let config = format!("require:\n  - rubocop-rails/extra\n  - rubocop-graphql\n{QUIET}");
    let Some(project) = with(&config) else {
        return;
    };
    for args in [["lint", "."], ["fmt", "."]] {
        let shown = project.rasp(&args);
        assert!(shown.text.contains("rubocop-rails/extra"), "{}", shown.text);
        assert!(
            !shown.text.contains("rubocop-rails-extra"),
            "{}",
            shown.text
        );
        assert_eq!(shown.code, Some(2), "{}", shown.text);
    }
}

#[test]
fn under_bundler_the_gem_belongs_in_the_gemfile() {
    let config = format!("plugins: rubocop-no-such-style\n{QUIET}");
    let Some(project) = with(&config) else {
        return;
    };
    let gemfile = project.root.join("Gemfile");
    let gemfile = gemfile.to_str().unwrap();
    for args in [["lint", "."], ["fmt", "."]] {
        let shown = project.rasp_with(&args, &[("BUNDLE_GEMFILE", gemfile)]);
        assert!(
            shown
                .text
                .contains("add rubocop-no-such-style to the Gemfile and run `bundle install`"),
            "{}",
            shown.text
        );
        assert!(!shown.text.contains("gem install"), "{}", shown.text);
    }
}

#[test]
fn an_old_department_of_a_missing_plugin_names_its_gem() {
    for department in ["GetText", "RailsI18n", "I18n"] {
        let config = format!(
            "require: rubocop-i18n\n{department}/DecorateString:\n  Enabled: false\n{QUIET}"
        );
        let Some(project) = Project::new(&[&[(".rubocop.yml", &config), ("a.rb", UGLY)]]) else {
            return;
        };
        let shown = project.rasp(&["lint", "."]);
        assert!(
            shown.text.contains("rubocop-i18n did not load"),
            "{}",
            shown.text
        );
        assert!(shown.text.contains("Layout/ExtraSpacing"), "{}", shown.text);
    }
}

#[test]
fn a_plugin_that_loaded_is_not_called_missing_for_a_cop_it_does_not_have() {
    let cop = "module RuboCop\n  module Cop\n    module I18n\n      module GetText\n        class Here < Base\n        end\n      end\n    end\n  end\nend\n";
    for name in ["GetText/DecorateString", "I18n/Typo"] {
        let config = format!("require: ./cop.rb\n{name}:\n  Enabled: false\n{QUIET}");
        let Some(project) =
            Project::new(&[&[(".rubocop.yml", &config), ("cop.rb", cop), ("a.rb", UGLY)]])
        else {
            return;
        };
        let shown = project.rasp(&["lint", "."]);
        assert!(shown.text.contains(name), "{}", shown.text);
        assert!(shown.text.contains("unrecognized cop"), "{}", shown.text);
        assert!(!shown.text.contains("did not load"), "{}", shown.text);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
    }
}

const OWN_COP: &str = "module RuboCop\n  module Cop\n    module RSpec\n      class Mine < Base\n        def on_int(node)\n          add_offense(node, message: 'mine')\n        end\n      end\n    end\n  end\nend\n";

#[test]
fn a_cop_of_the_project_does_not_hide_the_missing_plugin_of_its_department() {
    let config = format!(
        "plugins: rubocop-rspec\nrequire: ./cop.rb\nRSpec/ExampleLength:\n  Enabled: false\n{QUIET}"
    );
    let Some(project) = Project::new(&[&[
        (".rubocop.yml", &config),
        ("cop.rb", OWN_COP),
        ("a.rb", UGLY),
    ]]) else {
        return;
    };
    let shown = project.rasp(&["lint", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    for told in [
        "rubocop-rspec did not load",
        "RSpec/Mine",
        "Layout/ExtraSpacing",
    ] {
        assert!(shown.text.contains(told), "{told}: {}", shown.text);
    }
    assert!(!shown.text.contains("unrecognized"), "{}", shown.text);
    let shown = project.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(0), "{}", shown.text);
    assert_eq!(project.read("a.rb"), NEAT);
}

#[test]
fn a_config_that_is_wrong_in_another_way_still_names_the_missing_gem() {
    let config = format!("plugins: rubocop-graphql\nStyle/NoSuchCop:\n  Enabled: false\n{QUIET}");
    let Some(project) = with(&config) else {
        return;
    };
    let shown = project.rasp(&["lint", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    assert!(shown.text.contains("Style/NoSuchCop"), "{}", shown.text);
    assert!(
        shown
            .text
            .contains("rubocop-graphql did not load either; run `gem install rubocop-graphql`"),
        "{}",
        shown.text
    );
}

#[test]
fn a_plugin_that_the_missing_style_may_load_is_not_to_be_listed() {
    let config = format!(
        "inherit_gem:\n  acme-style: rubocop.yml\nRails/Output:\n  Enabled: false\n{QUIET}"
    );
    let Some(project) = with(&config) else {
        return;
    };
    for args in [["lint", "."], ["fmt", "."]] {
        let shown = project.rasp(&args);
        assert!(
            shown.text.contains("gem install acme-style`"),
            "{}",
            shown.text
        );
        assert!(!shown.text.contains("rubocop-rails"), "{}", shown.text);
    }
}

#[test]
fn a_plugin_of_the_project_itself_is_not_taken_for_a_gem() {
    for plugins in [
        "plugins: ./lib/mine\n",
        "plugins:\n  - mine:\n      require_path: ./lib/mine\n",
        "plugins:\n  - rubocop-mine:\n      require_path: ./lib/mine\n",
    ] {
        let Some(project) = with(&format!("{plugins}{QUIET}")) else {
            return;
        };
        let shown = project.rasp(&["lint", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        assert!(shown.text.contains("mine did not load"), "{}", shown.text);
        assert!(!shown.text.contains("gem install"), "{}", shown.text);
    }
}

#[test]
fn a_gem_that_is_no_plugin_yet_is_to_be_updated() {
    let home = "at = Gem::Specification.new('rubocop-rake', '0.6.0')\nGem.loaded_specs['rubocop-rake'] = at\n$LOAD_PATH.unshift(File.join(__dir__, 'lib'))\n";
    let config = format!("plugins: rubocop-rake\nrequire: ./old.rb\n{QUIET}");
    let Some(project) = Project::new(&[&[
        (".rubocop", "--require ./old.rb\n"),
        (".rubocop.yml", &config),
        ("old.rb", home),
        ("lib/rubocop-rake.rb", ""),
        ("a.rb", UGLY),
    ]]) else {
        return;
    };
    let shown = project.rasp(&["lint", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    assert!(
        shown.text.contains("run `gem update rubocop-rake`"),
        "{}",
        shown.text
    );
    assert!(
        shown
            .text
            .contains("rubocop-rake did not load as a plugin, so 3 files were not fully checked"),
        "{}",
        shown.text
    );
    assert!(!shown.text.contains("gem install"), "{}", shown.text);
}

#[test]
fn a_gem_that_is_no_plugin_belongs_under_require() {
    let config = format!("plugins:\n  - rubocop-ast\n  - rubocop-graphql\n{QUIET}");
    let Some(project) = with(&config) else {
        return;
    };
    let advice = "list rubocop-ast under `require` instead";
    let shown = project.rasp(&["lint", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    assert!(shown.text.contains(advice), "{}", shown.text);
    assert!(!shown.text.contains("gem update"), "{}", shown.text);
    let shown = project.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    assert!(shown.text.contains(advice), "{}", shown.text);
    assert!(!shown.text.contains("gem install"), "{}", shown.text);
    let config = format!("require: rubocop-ast\n{QUIET}");
    write(&project.root.join(".rubocop.yml"), &config);
    let shown = project.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(0), "{}", shown.text);
}

#[test]
fn a_local_plugin_with_the_name_of_a_gem_can_change_the_layout() {
    for (name, path) in [
        ("rubocop-rake", "./lib/mine"),
        ("rubocop-rails", "./lib/mine"),
        ("rubocop-rake", "lib/mine"),
        ("rubocop-graphql", "~/acme/plugin"),
    ] {
        let config = format!("plugins:\n  - {name}:\n      require_path: {path}\n{QUIET}");
        for mine in [None, Some("require 'acme_core'\n")] {
            let mut files = vec![(".rubocop.yml", &*config), ("a.rb", UGLY)];
            files.extend(mine.map(|text| ("lib/mine.rb", text)));
            let Some(project) = Project::new(&[&files]) else {
                return;
            };
            let shown = project.rasp(&["fmt", "."]);
            assert_eq!(shown.code, Some(2), "{}", shown.text);
            assert!(shown.text.contains(name), "{}", shown.text);
            assert!(!shown.text.contains("gem install"), "{}", shown.text);
            assert_eq!(project.read("a.rb"), UGLY);
        }
    }
    let config = format!("plugins:\n  - rubocop-rake:\n      require_path: rubocop/rake\n{QUIET}");
    let Some(project) = with(&config) else {
        return;
    };
    let shown = project.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(0), "{}", shown.text);
    let shown = project.rasp(&["lint", "."]);
    assert!(
        shown.text.contains("gem install rubocop-rake"),
        "{}",
        shown.text
    );
}

#[test]
fn a_plugin_that_conflicts_with_another_gem_does_not_stop_the_other_cops() {
    let paths = "$LOAD_PATH.unshift(File.join(__dir__, 'lib'))\n";
    let clash = "rbi = Gem::Specification.new('rbi', '0.5.0')\nprism = Gem::Specification.new('prism', '2.3.0')\nraise Gem::ConflictError.new(rbi, prism => [Gem::Dependency.new('prism', '~> 1.0')])\n";
    for key in ["plugins", "require"] {
        let config = format!("{key}: rubocop-sorbet\n{QUIET}");
        let Some(project) = Project::new(&[&[
            (".rubocop", "--require ./paths.rb\n"),
            (".rubocop.yml", &config),
            ("paths.rb", paths),
            ("lib/rubocop-sorbet.rb", clash),
            ("a.rb", UGLY),
        ]]) else {
            return;
        };
        let shown = project.rasp(&["lint", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        for told in [
            "rubocop-sorbet (Unable to activate rbi-0.5.0, because prism-2.3.0 conflicts with prism (~> 1.0)) did not load",
            "Layout/ExtraSpacing",
        ] {
            assert!(shown.text.contains(told), "{told}: {}", shown.text);
        }
        assert!(!shown.text.contains("gem install"), "{}", shown.text);
    }
}

#[test]
fn a_gem_named_by_its_file_is_told_once() {
    let config = format!(
        "require: rubocop/require_tools\nRequire/MissingRequireStatement:\n  Enabled: true\n{QUIET}"
    );
    let Some(project) = with(&config) else {
        return;
    };
    let shown = project.rasp(&["lint", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    assert!(
        shown.text.contains("rubocop/require_tools did not load"),
        "{}",
        shown.text
    );
    assert!(
        shown
            .text
            .contains("run `gem install rubocop-require_tools`"),
        "{}",
        shown.text
    );
    assert!(!shown.text.contains("in that config"), "{}", shown.text);
}

#[test]
fn a_gem_spelled_with_a_slash_is_the_same_gem() {
    let twice = format!("plugins: rubocop-rails\nrequire: rubocop/rails\n{QUIET}");
    let Some(project) = with(&twice) else {
        return;
    };
    let shown = project.rasp(&["lint", "."]);
    assert!(
        shown.text.contains("run `gem install rubocop-rails`"),
        "{}",
        shown.text
    );
    let along =
        format!("require: rubocop/rspec\nFactoryBot/CreateList:\n  Enabled: false\n{QUIET}");
    write(&project.root.join(".rubocop.yml"), &along);
    let shown = project.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(0), "{}", shown.text);
}

#[cfg(target_os = "linux")]
#[test]
fn a_missing_style_is_told_when_the_config_turns_every_cop_off() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;

    let config = "inherit_gem:\n  acme-style: rubocop.yml\nAllCops:\n  DisabledByDefault: true\n  Exclude:\n    - left/**/*\n";
    let Some(project) = Project::new(&[&[(".rubocop.yml", config), ("left/a.rb", UGLY)]]) else {
        return;
    };
    let name = OsStr::from_bytes(b"\xff.rb");
    std::fs::write(project.root.join("left").join(name), UGLY).unwrap();
    for args in [&["fmt", "."][..], &["fmt", "--check", "."]] {
        let shown = project.rasp(args);
        assert_eq!(shown.code, Some(0), "{}", shown.text);
    }
    std::fs::write(project.root.join(name), UGLY).unwrap();
    for args in [&["fmt", "."][..], &["fmt", "--check", "."]] {
        let shown = project.rasp(args);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        assert!(
            shown.text.contains("Unable to find gem acme-style"),
            "{}",
            shown.text
        );
    }
    assert_eq!(
        std::fs::read(project.root.join(name)).unwrap(),
        UGLY.as_bytes()
    );
}

const CLEAN: &str = "def one\n  1\nend\n";

const WIDER: &str =
    "RuboCop::ConfigLoader.default_configuration['Layout/IndentationWidth']['Width'] = 6\n";

struct Cached {
    project: Project,
    gems: PathBuf,
    variables: Vec<(&'static str, String)>,
}

impl Cached {
    fn new(files: Files<'_>) -> Option<Self> {
        let project = Project::new(&[files])?;
        let gems = project.root.with_file_name("gems");
        let cache = project.root.with_file_name("cache");
        let inherited = std::env::var_os("GEM_PATH").unwrap_or_default();
        let paths = std::iter::once(gems.clone()).chain(std::env::split_paths(&inherited));
        let paths = std::env::join_paths(paths).unwrap();
        let variables = vec![
            ("GEM_PATH", paths.into_string().unwrap()),
            (
                "RASP_CACHE_DIR",
                cache.into_os_string().into_string().unwrap(),
            ),
            ("RASP_NO_CACHE", String::new()),
        ];
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        for (rel, _) in files.iter().filter(|(rel, _)| rel.ends_with("a.rb")) {
            let mut writable = std::fs::File::options();
            let source = writable.write(true).open(project.root.join(rel)).unwrap();
            source.set_modified(then).unwrap();
        }
        Some(Self {
            project,
            gems,
            variables,
        })
    }

    fn spec(&self, version: &str) -> PathBuf {
        let name = format!("specifications/acme-style-{version}.gemspec");
        self.gems.join(name)
    }

    fn install(&self, version: &str, width: usize) {
        let text = format!(
            "Gem::Specification.new do |s|\n  s.name = 'acme-style'\n  s.version = '{version}'\n  s.summary = 'style'\n  s.authors = ['acme']\nend\n"
        );
        write(&self.spec(version), &text);
        let config = format!("gems/acme-style-{version}/rubocop.yml");
        let width = format!("{QUIET}Layout/IndentationWidth:\n  Width: {width}\n");
        write(&self.gems.join(config), &width);
    }

    fn rasp(&self, args: &[&str]) -> Shown {
        let variables = self.variables.iter();
        let variables: Vec<_> = variables.map(|(name, value)| (*name, &**value)).collect();
        self.project.rasp_with(args, &variables)
    }

    fn check(&self, file: &str, code: i32) {
        let shown = self.rasp(&["fmt", "--check", file]);
        assert_eq!(shown.code, Some(code), "{}", shown.text);
    }
}

const ACME: &str = "inherit_gem:\n  acme-style: rubocop.yml\n";

#[test]
fn a_cached_result_ends_when_a_gem_is_installed_updated_or_removed() {
    let Some(cached) = Cached::new(&[("sub/.rubocop.yml", ACME), ("sub/a.rb", CLEAN)]) else {
        return;
    };
    cached.check(".", 2);
    cached.install("1.0.0", 2);
    cached.check(".", 0);
    cached.check(".", 0);
    cached.install("1.1.0", 6);
    cached.check(".", 1);
    for version in ["1.0.0", "1.1.0"] {
        std::fs::remove_file(cached.spec(version)).unwrap();
    }
    cached.check(".", 2);
}

#[test]
fn a_cached_result_ends_when_the_code_of_the_project_changes() {
    const MINE: &str = "require 'lint_roller'\n\nclass Mine < LintRoller::Plugin\n  def about\n    LintRoller::About.new(name: 'mine', version: '1', homepage: '', description: '')\n  end\n\n  def supported?(_context)\n    true\n  end\n\n  def rules(_context)\n    LintRoller::Rules.new(type: :object, config_format: :rubocop, value: {})\n  end\nend\n";
    const DEEP: &str = "require_relative 'deep/width'\n";
    for (named, edited) in [
        ("require: ./lib/mine\n", "lib/mine.rb"),
        ("require:\n  - ./lib/mine\n", "lib/deep/width.rb"),
        ("require: ./beside\n", "lib/deep/width.rb"),
        (
            "plugins:\n  - mine:\n      plugin_class_name: Mine\n      require_path: ./lib/mine\n",
            "lib/mine.rb",
        ),
    ] {
        let config = format!("{named}{QUIET}");
        let mine = format!("{MINE}{DEEP}");
        let files = [
            (".rubocop.yml", &*config),
            ("lib/mine.rb", &*mine),
            ("lib/deep/width.rb", ""),
            ("beside.rb", "require_relative 'lib/mine'\n"),
            ("a.rb", CLEAN),
        ];
        let Some(cached) = Cached::new(&files) else {
            return;
        };
        cached.check("a.rb", 0);
        let before = cached.project.read(edited);
        let edited = cached.project.root.join(edited);
        write(&edited, &format!("{before}{WIDER}"));
        cached.check("a.rb", 1);
    }
}

#[cfg(unix)]
#[test]
fn a_cached_result_ends_when_the_ruby_of_a_folder_gets_another_gem() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(mut cached) = Cached::new(&[
        ("sub/.rubocop.yml", ACME),
        ("sub/.ruby-version", "3.4.0\n"),
        ("sub/a.rb", CLEAN),
    ]) else {
        return;
    };
    let (_, gems) = cached.variables.remove(0);
    let chosen = cached.project.root.with_file_name("rubocop");
    let script = format!(
        "#!/bin/sh\nif [ -f .ruby-version ]; then export GEM_PATH='{gems}'; fi\nexec '{}' \"$@\"\n",
        cached.project.rubocop.display()
    );
    write(&chosen, &script);
    std::fs::set_permissions(&chosen, std::fs::Permissions::from_mode(0o755)).unwrap();
    cached.project.rubocop = chosen;
    cached.install("1.0.0", 2);
    cached.check(".", 0);
    cached.install("1.1.0", 6);
    cached.check(".", 1);
}

#[test]
fn a_gem_that_is_there_but_holds_no_code_is_not_to_be_installed() {
    let spec = "Gem::Specification.new do |s|\n  s.name = 'rubocop-acme'\n  s.version = '1.0.0'\n  s.summary = 'style'\n  s.authors = ['acme']\nend\n";
    for (key, there) in [("require", false), ("require", true), ("plugins", true)] {
        let config = format!("{key}: rubocop-acme\n{QUIET}");
        let Some(cached) = Cached::new(&[(".rubocop.yml", &config), ("a.rb", UGLY)]) else {
            return;
        };
        if there {
            let specs = cached.gems.join("specifications");
            write(&specs.join("rubocop-acme-1.0.0.gemspec"), spec);
        }
        let shown = cached.rasp(&["fmt", "--check", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        for (told, wanted) in [
            ("rubocop-acme did not load", true),
            ("gem install rubocop-acme", !there),
        ] {
            assert_eq!(shown.text.contains(told), wanted, "{told} {}", shown.text);
        }
    }
}

#[test]
fn a_gem_that_conflicts_with_another_is_named_with_the_reason() {
    let needs = "Gem::Specification.new do |s|\n  s.name = 'rubocop-graphql'\n  s.version = '9.0.0'\n  s.summary = 'cops'\n  s.authors = ['acme']\n  s.add_dependency 'rubocop-ast', '< 0.1'\nend\n";
    for (key, style) in [("require", ""), ("plugins", ""), ("require", ACME)] {
        let config = format!("{style}{key}: rubocop-graphql\n{QUIET}");
        let Some(cached) = Cached::new(&[
            (".rubocop.yml", &config),
            ("a.rb", UGLY),
            ("bad.rb", "def x(\n"),
        ]) else {
            return;
        };
        let gems = &cached.gems;
        write(
            &gems.join("specifications/rubocop-graphql-9.0.0.gemspec"),
            needs,
        );
        write(
            &gems.join("gems/rubocop-graphql-9.0.0/lib/rubocop-graphql.rb"),
            "",
        );
        let shown = cached.rasp(&["lint", "."]);
        assert_eq!(shown.code, Some(2), "{}", shown.text);
        for told in [
            "rubocop-graphql (Unable to activate rubocop-graphql-9.0.0, because rubocop-ast",
            "Lint/Syntax",
        ] {
            assert!(shown.text.contains(told), "{told} {}", shown.text);
        }
        let ran = shown.text.contains("Layout/ExtraSpacing");
        assert_eq!(ran, style.is_empty(), "{}", shown.text);
        let install = shown.text.contains("gem install rubocop-graphql");
        assert!(!install, "{}", shown.text);
    }
}

#[test]
fn a_gem_that_needs_something_missing_is_named_with_the_reason() {
    let spec = "Gem::Specification.new do |s|\n  s.name = 'rubocop-rake'\n  s.version = '9.0.0'\n  s.summary = 'cops'\n  s.authors = ['acme']\n  s.metadata['default_lint_roller_plugin'] = 'Mine'\nend\n";
    for key in ["require", "plugins"] {
        let config = format!("{key}: rubocop-rake\n{QUIET}");
        let Some(cached) = Cached::new(&[(".rubocop.yml", &config), ("a.rb", UGLY)]) else {
            return;
        };
        let gems = &cached.gems;
        write(
            &gems.join("specifications/rubocop-rake-9.0.0.gemspec"),
            spec,
        );
        let code = gems.join("gems/rubocop-rake-9.0.0/lib/rubocop-rake.rb");
        write(&code, "require 'acme/support'\n");
        let shown = cached.rasp(&["lint", "."]);
        let reason = "rubocop-rake (cannot load such file -- acme/support) did not load";
        for (told, wanted) in [
            (reason, true),
            ("Layout/ExtraSpacing", true),
            ("gem install", false),
            ("gem update", false),
            ("under `require`", false),
        ] {
            assert_eq!(shown.text.contains(told), wanted, "{told} {}", shown.text);
        }
    }
}

#[test]
fn a_config_that_cannot_be_followed_gets_no_cached_result() {
    let wide = format!("{QUIET}Layout/IndentationWidth:\n  Width: 6\n");
    for (config, options, edited, after) in [
        ("inherit_from: conf/*.yml\n", "", "conf/x.yml", &*wide),
        ("", "--config conf/x.yml\n", "conf/x.yml", &wide),
        ("", "--require ./lib/w.rb\n", "lib/w.rb", WIDER),
        (
            "Layout/LineLength:\n  Max: 90\nLayout/LineLength:\n  Max: 90\nrequire: ./lib/w.rb\n",
            "",
            "lib/w.rb",
            WIDER,
        ),
    ] {
        let config = format!("{config}{QUIET}");
        let Some(cached) = Cached::new(&[
            (".rubocop.yml", &config),
            (".rubocop", options),
            ("conf/x.yml", QUIET),
            ("lib/w.rb", ""),
            ("a.rb", CLEAN),
        ]) else {
            return;
        };
        cached.check("a.rb", 0);
        write(&cached.project.root.join(edited), after);
        cached.check("a.rb", 1);
    }
}

#[test]
fn a_gem_that_conflicts_gets_no_command_that_cannot_help() {
    let needs = "Gem::Specification.new do |s|\n  s.name = 'rubocop-sorbet'\n  s.version = '9.0.0'\n  s.summary = 'cops'\n  s.authors = ['acme']\n  s.add_dependency 'rubocop-ast', '< 0.1'\nend\n";
    let config = format!("require:\n  - rubocop-sorbet\n  - rubocop-rspec\n{QUIET}");
    let Some(cached) = Cached::new(&[(".rubocop.yml", &config), ("a.rb", UGLY)]) else {
        return;
    };
    let shown = cached.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    let install = "run `gem install rubocop-sorbet`";
    assert!(shown.text.contains(install), "{}", shown.text);
    let gems = &cached.gems;
    write(
        &gems.join("specifications/rubocop-sorbet-9.0.0.gemspec"),
        needs,
    );
    let code = gems.join("gems/rubocop-sorbet-9.0.0/lib/rubocop-sorbet.rb");
    write(&code, "");
    let shown = cached.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    let told = "rubocop-sorbet (Unable to activate";
    assert!(shown.text.contains(told), "{}", shown.text);
    assert!(!shown.text.contains("gem install"), "{}", shown.text);
}

#[test]
fn a_missing_style_is_told_when_a_gemfile_has_no_lock() {
    let config =
        format!("{ACME}{QUIET}").replace("AllCops:\n", "AllCops:\n  Exclude:\n    - left/*\n");
    let Some(project) = Project::new(&[&[
        (".rubocop.yml", &config),
        ("Gemfile", "source 'https://rubygems.org'\n"),
    ]]) else {
        return;
    };
    for (file, code) in [("a.rb", 2), ("left/a.rb", 0)] {
        write(&project.root.join(file), UGLY);
        let shown = project.piped(&["fmt", "--stdin-filepath", file], UGLY);
        assert_eq!(shown.code, Some(code), "{}", shown.text);
        let told = shown.text.contains("acme-style did not load");
        assert_eq!(told, code == 2, "{}", shown.text);
    }
}

#[test]
fn gems_that_rubocop_rspec_brings_along_are_not_to_be_listed() {
    let config = format!(
        "require:\n  - rubocop/rspec\n  - rubocop-rspec\nFactoryBot/CreateList:\n  Enabled: false\n{QUIET}"
    );
    let Some(project) = with(&config) else {
        return;
    };
    let shown = project.rasp(&["lint", "."]);
    assert_eq!(shown.code, Some(2), "{}", shown.text);
    assert!(!shown.text.contains("in that config"), "{}", shown.text);
    assert!(
        shown.text.contains("run `gem install rubocop-rspec`"),
        "{}",
        shown.text
    );
    let shown = project.rasp(&["fmt", "."]);
    assert_eq!(shown.code, Some(0), "{}", shown.text);
}

#[test]
fn an_edit_to_code_that_a_loader_beside_the_config_finds_ends_the_cached_result() {
    let cop = |body: &str| {
        format!(
            "module RuboCop\n  module Cop\n    module Layout\n      class Mine < Base\n        extend AutoCorrector\n        MSG = 'no'.freeze\n        def on_new_investigation\n          {body}\n        end\n      end\n    end\n  end\nend\n"
        )
    };
    let fixes = "comment = processed_source.comments.first\n          comment && add_offense(comment) { |corrector| corrector.remove(comment) }";
    let globs = "Dir[File.join(__dir__, 'cop', '*.rb')].each { |file| require file }\n";
    for (place, loader) in [
        (
            "rubocop_ext.rb",
            "Dir[File.join(__dir__, 'cops', '*.rb')].each { |file| require file }\n",
        ),
        (
            "rubocop_ext.rb",
            "require File.expand_path('cops/one', __dir__)\n",
        ),
        (
            "rubocop_ext.rb",
            "%w[cops/one].each { |name| require_relative name }\n",
        ),
        ("rubocop_ext.rb", "load 'cops/one.rb'\n"),
        (
            "rubocop_ext.rb",
            "$LOAD_PATH.unshift('cops')\nrequire 'one'\n",
        ),
        ("rubocop/ext.rb", "require './cops/one'\n"),
        (
            "rubocop/ext.rb",
            "Dir['cops/*.rb'].each { |file| require File.expand_path(file) }\n",
        ),
        ("rubocop/ext.rb", globs),
    ] {
        let config = format!("require: ./{place}\n{QUIET}");
        let Some(cached) = Cached::new(&[
            (".rubocop.yml", &config),
            (place, loader),
            ("rubocop/cop/one.rb", "require_relative '../../cops/one'\n"),
            ("cops/one.rb", &cop("nil")),
            ("a.rb", "puts 1 # x\n"),
        ]) else {
            return;
        };
        cached.check("a.rb", 0);
        write(&cached.project.root.join("cops/one.rb"), &cop(fixes));
        cached.check("a.rb", 1);
    }
}

#[test]
fn an_edit_to_a_file_that_a_cop_reads_ends_the_cached_result() {
    for words in [
        "\"in #{File.read('words.txt')}\"",
        "[/[\"']/, File.read('words.txt')].last",
        "File.new('words.txt').read",
        "File.read(File.join(__dir__, 'words.txt'))",
        "JSON.load_file(File.join(__dir__, 'words.txt'))",
        "Dir.children(File.join(__dir__, 'words')).join",
        "<<~X\n  in #{File.read('words.txt')}\nX\n",
    ] {
        let cop = format!(
            "require 'json'\nmodule RuboCop\n  module Cop\n    module Layout\n      class Mine < Base\n        extend AutoCorrector\n        MSG = 'no'.freeze\n        WORDS = {words}\n        def on_new_investigation\n          comment = processed_source.comments.first\n          comment && WORDS.include?('on') && add_offense(comment) {{ |corrector| corrector.remove(comment) }}\n        end\n      end\n    end\n  end\nend\n"
        );
        let config = format!("require: ./lib/own.rb\n{QUIET}");
        let Some(cached) = Cached::new(&[
            (".rubocop.yml", &config),
            ("lib/own.rb", &cop),
            ("words.txt", "[\"off\"]"),
            ("lib/words.txt", "[\"off\"]"),
            ("lib/words/a.txt", ""),
            ("a.rb", "puts 1 # x\n"),
        ]) else {
            return;
        };
        cached.check("a.rb", 0);
        for (file, text) in [
            ("words.txt", "[\"on\"]"),
            ("lib/words.txt", "[\"on\"]"),
            ("lib/words/on.txt", ""),
        ] {
            write(&cached.project.root.join(file), text);
        }
        cached.check("a.rb", 1);
    }
}

#[test]
fn an_edit_to_a_config_that_an_option_names_ends_the_cached_result() {
    let config = |on: bool| format!("{QUIET}Layout/ExtraSpacing:\n  Enabled: {on}\n");
    for option in ["-Dc other.yml", "--conf other.yml"] {
        let (off, on) = (config(false), config(true));
        let Some(cached) = Cached::new(&[
            (".rubocop.yml", QUIET),
            (".rubocop", option),
            ("other.yml", &off),
            ("a.rb", "x  = 1\nputs x\n"),
        ]) else {
            return;
        };
        cached.check("a.rb", 0);
        write(&cached.project.root.join("other.yml"), &on);
        cached.check("a.rb", 1);
    }
}

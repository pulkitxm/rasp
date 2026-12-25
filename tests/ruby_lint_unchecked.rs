use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Files<'a> = &'a [(&'a str, &'a str)];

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
    dir: tempfile::TempDir,
}

struct Report {
    code: Option<i32>,
    rules: Vec<String>,
    failed: Vec<String>,
}

impl Project {
    fn new(files: Files<'_>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let project = Self { dir };
        for (rel, text) in files {
            let path = project.root().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(project.root())
            .status()
            .unwrap();
        assert!(status.success());
        project
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("a project")
    }

    fn lint(&self, env: &[(&str, &Path)]) -> Report {
        self.lint_paths(&["."], env)
    }

    fn lint_paths(&self, paths: &[&str], env: &[(&str, &Path)]) -> Report {
        Self::lint_in(&self.root(), paths, env)
    }

    fn command(dir: &Path, args: &[&str], env: &[(&str, &Path)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .arg("lint")
            .args(args)
            .current_dir(dir)
            .env("NO_COLOR", "1")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("BUNDLE_GEMFILE")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("GOFLAGS")
            .env_remove("GOTOOLCHAIN");
        for (key, value) in env {
            _ = command.env(key, value);
        }
        command.output().unwrap()
    }

    fn lint_in(dir: &Path, paths: &[&str], env: &[(&str, &Path)]) -> Report {
        let args = [&["--output-format", "json"], paths].concat();
        let output = Self::command(dir, &args, env);
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let report: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {stderr}"));
        let text = |value: &serde_json::Value| value.as_str().unwrap().to_owned();
        let mut rules: Vec<String> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| format!("{}:{} {}", text(&d["path"]), d["line"], text(&d["rule"])))
            .collect();
        rules.sort();
        rules.dedup();
        Report {
            code: output.status.code(),
            rules,
            failed: report["failed"]
                .as_array()
                .unwrap()
                .iter()
                .map(|failure| text(&failure["message"]))
                .collect(),
        }
    }
}

#[test]
fn a_config_that_excludes_every_file_needs_no_gem() {
    let config = "plugins: rubocop-graphql\nAllCops:\n  Exclude:\n    - \"**/*\"\n";
    let Some(report) = ruby_with(&[(".rubocop.yml", config), ("a.rb", "puts 1  \n")]) else {
        return;
    };
    assert!(report.failed.is_empty(), "{:?}", report.failed);
}

#[test]
fn a_ruby_file_that_rubocop_excludes_does_not_count_as_checked() {
    let Some(rubocop) = official() else {
        return;
    };
    let env = [("RASP_RUBOCOP", &*rubocop)];
    let clean = "# frozen_string_literal: true\n\nputs 1\n";
    let own = "AllCops:\n  Exclude:\n    - gen/**/*\n";
    for (config, path) in [("", "tmp/a.rb"), (own, "gen/é [1].rb")] {
        let project = Project::new(&[
            (".rubocop.yml", config),
            (path, "def a(\r\n"),
            ("ok.rb", clean),
        ]);
        let folder = path.split('/').next().unwrap();
        for asked in [path, folder, ".", "."] {
            let args = ["--output-format", "json", asked];
            let output = Project::command(&project.root(), &args, &env);
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(
                report["skipped"],
                serde_json::json!([{"path": path, "reason": "left out by RuboCop", "byDesign": true}]),
                "{asked} {report}"
            );
            assert_eq!(
                report["filesChecked"],
                usize::from(asked == "."),
                "{report}"
            );
            assert_eq!(output.status.code(), Some(0), "{report}");
        }
        let output = Project::command(&project.root(), &[folder], &env);
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("no file was checked"), "{text}");
    }
}

fn ruby(config: &str) -> Option<Report> {
    ruby_with(&[(".rubocop.yml", config)])
}

fn ruby_with(configs: Files<'_>) -> Option<Report> {
    let rubocop = official()?;
    let files = [
        (
            "a.rb",
            "# frozen_string_literal: true\n\nputs 1 # rubocop:disable GraphQL/Foo\nx = 1 if x = 2\nputs 2 # rubocop:disable Lint/Void\n",
        ),
        ("broken.rb", "# frozen_string_literal: true\n\ndef (\n"),
        (
            "spec/crlf.rb",
            "# frozen_string_literal: true\r\n\r\nputs 1  \r\n",
        ),
        ("empty.rb", ""),
        (
            "engines/an engine/b.rb",
            "# frozen_string_literal: true\n\nputs 'é'  \ny = 1 if y = 2\n",
        ),
    ];
    let project = Project::new(&[configs, &files].concat());
    Some(project.lint(&[("RASP_RUBOCOP", &rubocop)]))
}

const QUIET: &str = "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\nLayout/EndOfLine:\n  Enabled: false\n";

#[test]
fn a_cop_that_fails_on_a_file_is_told() {
    let cop = "module RuboCop\n  module Cop\n    module Lint\n      class Boom < Base\n        def on_send(node)\n          raise 'boom' if node.method?(:boom)\n        end\n      end\n    end\n  end\nend\n";
    let config = format!("require: ./boom.rb\n{QUIET}");
    let Some(report) = ruby_with(&[
        (".rubocop.yml", &config),
        ("boom.rb", cop),
        ("a b/c.rb", "boom 1  \n"),
        ("d.rb", "boom 1\n"),
        ("e.rb", "boom 1\n"),
        ("f.rb", "boom 1\n"),
    ]) else {
        return;
    };
    let found = "a b/c.rb:1 rubocop/Layout/TrailingWhitespace".to_owned();
    assert!(report.rules.contains(&found), "{:?}", report.rules);
    assert_eq!(
        report.failed,
        [
            "rubocop could not lint a b/c.rb, d.rb, e.rb, f.rb: RuboCop itself failed in Lint/Boom, so that cop did not finish"
        ]
    );
    assert_eq!(report.code, Some(2));
}

#[test]
fn a_cop_that_does_not_exist_still_stops_rubocop() {
    let Some(report) = ruby(&format!("{QUIET}Style/NoSuchCop:\n  Enabled: true\n")) else {
        return;
    };
    assert!(report.rules.is_empty(), "{:?}", report.rules);
    assert!(
        report.failed[0].contains("unrecognized cop or department Style/NoSuchCop"),
        "{:?}",
        report.failed
    );
    assert_eq!(report.code, Some(2));
}

#[test]
fn a_folder_that_needs_a_missing_gem_leaves_the_other_folders_checked() {
    let Some(rubocop) = official() else {
        return;
    };
    let dirty = "# frozen_string_literal: true\n\nputs 1  \n";
    let path = path_with(&rubocop);
    for env in [("RASP_RUBOCOP", &*rubocop), ("PATH", &*path)] {
        for (config, named) in [
            ("plugins: rubocop-graphql\n", "rubocop-graphql"),
            (
                "inherit_gem:\n  rubocop-no-such-style: a.yml\n",
                "rubocop-no-such-style",
            ),
            ("Style/NoSuchCop:\n  Enabled: true\n", "Style/NoSuchCop"),
        ] {
            let nested = format!("{config}{QUIET}");
            let project = Project::new(&[
                (".rubocop.yml", QUIET),
                ("a.rb", dirty),
                ("engines/an engine/.rubocop.yml", &nested),
                ("engines/an engine/b.rb", dirty),
            ]);
            let args = ["--output-format", "json", "."];
            let output = Project::command(&project.root(), &args, &[env]);
            let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let report = project.lint(&[env]);
            let found = "a.rb:3 rubocop/Layout/TrailingWhitespace".to_owned();
            assert!(report.rules.contains(&found), "{config} {:?}", report.rules);
            assert!(
                report.failed.iter().any(|told| told.contains(named)),
                "{config} {:?}",
                report.failed
            );
            assert_eq!(report.code, Some(2), "{config}");
            assert_eq!(json["filesChecked"], 1, "{config} {json}");

            let output = Project::command(&project.root(), &["--fix", "."], &[env]);
            let text = |name: &str| std::fs::read_to_string(project.root().join(name)).unwrap();
            assert_eq!(output.status.code(), Some(2), "{config}");
            assert_eq!(text("a.rb"), dirty.replace("  \n", "\n"), "{config}");
            assert_eq!(text("engines/an engine/b.rb"), dirty, "{config}");
        }
    }
}

fn path_with(rubocop: &Path) -> PathBuf {
    let path = std::env::var_os("PATH").unwrap();
    let paths = std::iter::once(rubocop.parent().unwrap().to_path_buf());
    PathBuf::from(std::env::join_paths(paths.chain(std::env::split_paths(&path))).unwrap())
}

const NO_FOO: &str = "module RuboCop\n  module Cop\n    module Local\n      class NoFoo < Base\n        extend AutoCorrector\n        def on_send(node)\n          return unless %i[foo bar].include?(node.method_name)\n          add_offense(node, message: 'No foo.') { |fix| fix.replace(node, node.method?(:foo) ? 'bar' : 'foo') }\n        end\n      end\n    end\n  end\nend\n";

#[test]
fn a_folder_with_its_own_cops_is_checked_next_to_one_with_a_missing_gem() {
    let Some(rubocop) = official() else {
        return;
    };
    let path = path_with(&rubocop);
    let cops = format!("require: ./nofoo.rb\n{QUIET}");
    let missing = format!("require: rubocop-graphql\n{QUIET}");
    for accepted in ["", "[ruby]\nallow_unfollowed_settings = true\n"] {
        let project = Project::new(&[
            ("rasp.toml", accepted),
            ("a/.rubocop.yml", &missing),
            ("a/x.rb", "# frozen_string_literal: true\n\nputs 1\n"),
            ("b/.rubocop.yml", &cops),
            ("b/nofoo.rb", NO_FOO),
            ("b/x.rb", "# frozen_string_literal: true\n\nfoo\n"),
        ]);
        for env in [("RASP_RUBOCOP", &*rubocop), ("PATH", &*path)] {
            let report = project.lint(&[env]);
            let found = "b/x.rb:3 rubocop/Local/NoFoo".to_owned();
            assert!(report.rules.contains(&found), "{:?}", report.rules);
            assert!(
                !report.failed.iter().any(|told| told.contains("nofoo")),
                "{:?}",
                report.failed
            );
        }
    }
}

#[test]
fn corrections_that_undo_each_other_leave_the_file_and_are_told() {
    let Some(rubocop) = official() else {
        return;
    };
    let path = path_with(&rubocop);
    let config = format!("require: ./nofoo.rb\n{QUIET}");
    let endless = "# frozen_string_literal: true\n\nfoo\nputs( 1 )\n";
    for env in [("RASP_RUBOCOP", &*rubocop), ("PATH", &*path)] {
        let project = Project::new(&[
            (".rubocop.yml", &config),
            ("nofoo.rb", NO_FOO),
            ("a.rb", endless),
            ("b.rb", "# frozen_string_literal: true\n\nputs 1  \n"),
        ]);
        let output = Project::command(&project.root(), &["--fix", "a.rb", "b.rb"], &[env]);
        let text = |name: &str| std::fs::read_to_string(project.root().join(name)).unwrap();
        let told = String::from_utf8_lossy(&output.stderr);
        assert_eq!(text("a.rb"), endless, "{told}");
        assert_eq!(text("b.rb"), "# frozen_string_literal: true\n\nputs 1\n");
        assert!(
            told.contains("a.rb: left unchanged, because the corrections of Local/NoFoo undo"),
            "{told}"
        );
    }
}

#[test]
fn a_file_that_only_rubocop_knows_to_exclude_is_not_counted_as_checked() {
    let Some(rubocop) = official() else {
        return;
    };
    let path = path_with(&rubocop);
    let clean = "# frozen_string_literal: true\n\nputs 1\n";
    let other = format!("{QUIET}  # end\n").replace("AllCops:\n", "AllCops:\n  Exclude: [gen/*]\n");
    let loops = "AllCops:\n  NewCops: disable\n  Exclude:\n<% %w[gen].each do |dir| %>\n    - <%= dir %>/*\n<% end %>\n";
    let option = ("-c other.yml\n", QUIET, &*other);
    for (options, config, other) in [option, ("", loops, "")] {
        let project = Project::new(&[
            (".rubocop", options),
            (".rubocop.yml", config),
            ("other.yml", other),
            ("ok.rb", clean),
            ("gen/a.rb", "x  = 1\n"),
        ]);
        for env in [("RASP_RUBOCOP", &*rubocop), ("PATH", &*path)] {
            let args = ["--output-format", "json", "ok.rb", "gen"];
            let output = Project::command(&project.root(), &args, &[env]);
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(report["filesChecked"], 1, "{options}{report}");
            assert_eq!(report["skipped"][0]["path"], "gen/a.rb", "{report}");
            assert_eq!(output.status.code(), Some(0), "{report}");
        }
    }
}

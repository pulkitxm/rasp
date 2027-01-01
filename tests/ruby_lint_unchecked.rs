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
    stderr: String,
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
            stderr,
        }
    }
}

fn empty() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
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
                2 * usize::from(asked == "."),
                "{report}"
            );
            assert_eq!(output.status.code(), Some(0), "{report}");
        }
        let output = Project::command(&project.root(), &[folder], &env);
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("no file was checked"), "{text}");
    }
}

const ASKS_TO_STOP: (&str, &str) = (".rubocop", "--require ./node_modules/stop.rb\n");
const STOPS_EARLY: (&str, &str) = (
    "node_modules/stop.rb",
    "module StopsEarly\n  def initialize(options, store)\n    super(options.merge(fail_fast: true, parallel: false), store)\n  end\nend\nRuboCop::Runner.prepend(StopsEarly)\n",
);

#[test]
fn files_that_rubocop_never_got_to_are_told() {
    for config in [QUIET, "AllCops:\n  SuggestExtensions: false\n"] {
        let configs = [ASKS_TO_STOP, STOPS_EARLY, (".rubocop.yml", config)];
        let Some(report) = ruby_with(&configs) else {
            return;
        };
        assert!(
            report.failed[0].contains("RuboCop stopped after 1 of 5 files; 4 files not checked"),
            "{:?}",
            report.failed
        );
        assert_eq!(report.code, Some(2));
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
fn the_cops_of_the_plugins_that_loaded_run_and_the_missing_plugin_is_named() {
    let Some(plain) = ruby(QUIET) else {
        return;
    };
    let config = format!("{QUIET}GraphQL/Foo:\n  Enabled: true\n");
    for key in ["plugins", "require"] {
        let Some(report) = ruby(&format!("{key}:\n  - rubocop-graphql\n{config}")) else {
            return;
        };
        let expected: Vec<&String> = plain
            .rules
            .iter()
            .filter(|rule| !rule.ends_with("Directive") && !rule.ends_with("DirectiveSyntax"))
            .collect();
        assert!(expected.len() > 2 && expected.len() < plain.rules.len());
        assert_eq!(report.rules.iter().collect::<Vec<_>>(), expected);
        assert_eq!(
            report.failed,
            [
                "rubocop could not lint .rubocop.yml: rubocop-graphql did not load, so 5 files were not checked by its cops or by Lint/CopDirectiveSyntax, Lint/MissingCopEnableDirective, Lint/RedundantCopDisableDirective, Lint/RedundantCopEnableDirective, Migration/DepartmentName, Style/DirectiveScope, Style/DisableCopsWithinSourceCodeDirective; run `gem install rubocop-graphql`"
            ]
        );
        assert_eq!(report.code, Some(2));
    }
    let report = ruby(&config).unwrap();
    assert!(
        report.failed[0].ends_with(
            "Style/DisableCopsWithinSourceCodeDirective; list rubocop-graphql under `plugins` in that config"
        ),
        "{:?}",
        report.failed
    );
}

#[test]
fn a_missing_gem_that_may_configure_every_cop_leaves_only_the_syntax_check() {
    for config in [
        "inherit_gem:\n  rubocop-no-such-style: rubocop.yml\n",
        "plugins: rubocop-no-such-style\n",
        "require: rubocop-no-such-style\n",
    ] {
        let Some(report) = ruby(&format!("{config}{QUIET}")) else {
            return;
        };
        assert_eq!(
            report.rules,
            ["broken.rb:3 rubocop/Lint/Syntax"],
            "{config}"
        );
        assert_eq!(
            report.failed,
            [
                "rubocop could not lint .rubocop.yml: rubocop-no-such-style did not load, so only the syntax of 5 files was checked; run `gem install rubocop-no-such-style`"
            ]
        );
    }
}

#[test]
fn a_missing_plugin_invents_nothing_and_a_misspelled_cop_is_still_told() {
    let plugin = "plugins: rubocop-rails\n";
    let Some(report) = ruby_with(&[
        (
            ".rubocop.yml",
            &format!(
                "{plugin}AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n  MigratedSchemaVersion: '20250101000000'\nLayout/EndOfLine:\n  Enabled: false\n"
            ),
        ),
        ("db/migrate/20200101000000_old.rb", "puts 1  \n"),
        ("db/migrate/20260101000000_new.rb", "puts 1  \n"),
        (
            "app.rb",
            "# frozen_string_literal: true\n\nputs 1 # rubocop:disable Rails\n",
        ),
    ]) else {
        return;
    };
    let about = |path: &str| {
        report
            .rules
            .iter()
            .filter(|rule| rule.starts_with(path))
            .count()
    };
    assert_eq!(
        about("db/migrate/20200101000000_old.rb"),
        0,
        "{:?}",
        report.rules
    );
    assert!(
        about("db/migrate/20260101000000_new.rb") > 0,
        "{:?}",
        report.rules
    );
    assert_eq!(about("app.rb"), 0, "{:?}", report.rules);
    let report = ruby(&format!(
        "{plugin}{QUIET}Style/NoSuchCop:\n  Enabled: true\n"
    ))
    .unwrap();
    assert!(
        report.failed[0].contains("unrecognized cop or department Style/NoSuchCop"),
        "{:?}",
        report.failed
    );
}

#[test]
fn a_local_cop_file_that_needs_a_missing_plugin_leaves_only_the_syntax_check() {
    for (text, told) in [
        (
            "require 'rubocop-rake'\n",
            "rubocop-rake and ./lib/cops.rb (cannot load such file -- rubocop-rake)",
        ),
        ("raise 'boom'\n", "rubocop-graphql and ./lib/cops.rb (boom)"),
    ] {
        let plugin = if told.contains("graphql") {
            "plugins: rubocop-graphql\n"
        } else {
            ""
        };
        let config = format!("{plugin}require: ./lib/cops.rb\n{QUIET}");
        let Some(report) = ruby_with(&[(".rubocop.yml", &config), ("lib/cops.rb", text)]) else {
            return;
        };
        assert_eq!(report.rules, ["broken.rb:3 rubocop/Lint/Syntax"], "{told}");
        assert!(
            report.failed[0].starts_with(&format!(
                "rubocop could not lint .rubocop.yml: {told} did not load, so only the syntax"
            )),
            "{:?}",
            report.failed
        );
    }
}

#[test]
fn many_configs_that_need_the_same_gem_are_told_in_one_message() {
    for gem in ["rubocop-graphql", "rubocop-md"] {
        let needs = format!("plugins: {gem}\n{QUIET}");
        let short = format!("{needs}Layout/LineLength:\n  Enabled: false\n");
        let Some(report) = ruby_with(&[
            ("a/.rubocop.yml", &needs),
            ("a/a.rb", "puts 1  \n"),
            ("b/.rubocop.yml", &short),
            ("b/b.rb", "puts 1  \n"),
        ]) else {
            return;
        };
        assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
        let told = format!(
            "rubocop could not lint a/.rubocop.yml, b/.rubocop.yml: {gem} did not load, so 2 files were not checked"
        );
        assert!(report.failed[0].starts_with(&told), "{:?}", report.failed);
        for path in ["a/a.rb", "b/b.rb"] {
            let below = format!("{path}:1 rubocop/Layout/TrailingWhitespace");
            assert!(report.rules.contains(&below), "{:?}", report.rules);
        }
    }
}

fn told(report: &Report, wanted: &str) {
    let told = report.failed.iter().any(|failed| failed.contains(wanted));
    assert!(told, "{wanted}: {:?}", report.failed);
    assert_eq!(report.code, Some(2), "{}", report.stderr);
}

#[test]
fn a_batch_that_rubocop_never_finished_is_told_next_to_the_others() {
    let stop = "exit!(3) if ARGV.any? { |file| file.end_with?('z.rb') }\n";
    let (folder, count) = if cfg!(windows) {
        (String::new(), 266)
    } else {
        (format!("{}/", "d".repeat(240)).repeat(3), 720)
    };
    let names: Vec<String> = (0..count)
        .map(|index| format!("{folder}a{index:03}.rb"))
        .collect();
    for (plugin, all) in [("", 1), ("plugins: rubocop-graphql\n", 2)] {
        let config = format!("{plugin}require: ./stop.rb\n{QUIET}");
        let ruby = names.iter().map(|name| (name.as_str(), "puts 1  \n"));
        let mut files: Vec<(&str, &str)> = ruby.collect();
        files.extend([(".rubocop.yml", config.as_str()), ("z.rb", "puts 1  \n")]);
        files.push(("stop.rb", stop));
        let Some(rubocop) = official() else {
            return;
        };
        let project = Project::new(&files);
        let report = project.lint(&[("RASP_RUBOCOP", &rubocop)]);
        assert_eq!(report.failed.len(), all, "{:?}", report.failed);
        told(&report, "; this is about ");
        told(&report, " to z.rb");
    }
}

#[test]
fn a_config_whose_rubocop_never_ends_leaves_the_others_checked() {
    let Some(rubocop) = official() else {
        return;
    };
    let rubocop = rubocop.as_path();
    std::thread::scope(|scope| {
        for gemfile in ["Gemfile", "none.txt"] {
            drop(scope.spawn(move || leaves_the_others_checked(rubocop, gemfile)));
        }
    });
}

fn leaves_the_others_checked(rubocop: &Path, gemfile: &str) {
    let slow = format!("require: ./slow.rb\n{QUIET}");
    let project = Project::new(&[
        ("rasp.toml", "[limits]\ntimeout = 25\n"),
        ("p/.rubocop.yml", &slow),
        (&format!("p/{gemfile}"), ""),
        ("p/slow.rb", "sleep 300\n"),
        ("q/.rubocop.yml", QUIET),
        (&format!("q/{gemfile}"), ""),
        ("q/b.rb", "puts 1  \n"),
    ]);
    let report = project.lint(&[("RASP_RUBOCOP", rubocop)]);
    let below = "q/b.rb:1 rubocop/Layout/TrailingWhitespace".to_owned();
    assert!(report.rules.contains(&below), "{:?}", report.rules);
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert_eq!(report.code, Some(2), "{}", report.stderr);
    let failure = "rasp: rubocop could not lint p/.rubocop.yml: ";
    assert!(report.stderr.contains(failure), "{}", report.stderr);
    assert!(report.stderr.contains("timed out"), "{}", report.stderr);
}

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
fn a_plugin_that_is_not_listed_excludes_nothing() {
    let Some(rubocop) = official() else {
        return;
    };
    let config = format!("{QUIET}Rails/Output:\n  Enabled: true\n");
    let project = Project::new(&[(".rubocop.yml", &config), ("bin/x.rb", "def (\n")]);
    let report = project.lint(&[("RASP_RUBOCOP", &rubocop)]);
    assert_eq!(report.rules, ["bin/x.rb:1 rubocop/Lint/Syntax"]);
    told(&report, "list rubocop-rails under `plugins` in that config");
}

#[test]
fn a_run_that_stops_early_still_names_the_missing_plugin() {
    let config = format!("plugins: rubocop-graphql\n{QUIET}");
    let configs = [ASKS_TO_STOP, STOPS_EARLY, (".rubocop.yml", &*config)];
    let Some(report) = ruby_with(&configs) else {
        return;
    };
    told(&report, "RuboCop stopped after ");
    told(&report, "rubocop-graphql did not load, so ");
}

#[cfg(unix)]
#[test]
fn a_run_that_stops_early_says_so_when_the_temporary_folder_is_a_link() {
    let Some(rubocop) = official() else {
        return;
    };
    let real = empty();
    let link = empty();
    let link = link.path().join("tmp");
    std::os::unix::fs::symlink(real.path(), &link).unwrap();
    for plugin in ["", "plugins: rubocop-graphql\n"] {
        let config = format!("{plugin}{QUIET}");
        let project = Project::new(&[
            ASKS_TO_STOP,
            STOPS_EARLY,
            (".rubocop.yml", &config),
            ("a.rb", "puts 1  \n"),
            ("b.rb", "puts 1  \n"),
        ]);
        let report = project.lint(&[("RASP_RUBOCOP", &rubocop), ("TMPDIR", &link)]);
        told(&report, ".rubocop.yml: RuboCop stopped after ");
        assert!(!report.stderr.contains("symlink"), "{}", report.stderr);
        let failed = report.failed.join("\n");
        assert!(!failed.contains("symlink"), "{failed}");
    }
}

#[test]
fn a_missing_plugin_of_the_home_folder_is_not_told_as_a_run_that_failed() {
    let Some(rubocop) = official() else {
        return;
    };
    let home = empty();
    let config = format!("plugins: rubocop-graphql\n{QUIET}");
    std::fs::write(home.path().join(".rubocop.yml"), config).unwrap();
    let clean = "# frozen_string_literal: true\n\nputs 1\n";
    let report =
        Project::new(&[("a.rb", clean)]).lint(&[("RASP_RUBOCOP", &rubocop), ("HOME", home.path())]);
    let start = "rubocop could not lint your RuboCop config: rubocop-graphql did not load";
    told(&report, start);
}

const ENGINE: &str = "engines/an engine/.rubocop.yml";

#[test]
fn a_nested_config_that_needs_a_missing_gem_leaves_the_other_folders_checked() {
    let Some(plain) = ruby(QUIET) else {
        return;
    };
    let below = |rule: &&String| rule.starts_with("engines/");
    assert!(
        plain.rules.iter().any(|rule| below(&rule)),
        "{:?}",
        plain.rules
    );
    for (config, reason) in [
        (
            "plugins: rubocop-graphql\n",
            "rubocop-graphql did not load, so 1 file was not checked by its cops or by Lint/CopDirectiveSyntax, Lint/MissingCopEnableDirective, Lint/RedundantCopDisableDirective, Lint/RedundantCopEnableDirective, Migration/DepartmentName, Style/DirectiveScope, Style/DisableCopsWithinSourceCodeDirective; run `gem install rubocop-graphql`",
        ),
        (
            "plugins: rubocop-no-such-style\n",
            "rubocop-no-such-style did not load, so only the syntax of 1 file was checked; run `gem install rubocop-no-such-style`",
        ),
        (
            "Style/NoSuchCop:\n  Enabled: true\n",
            "failed: Error: unrecognized cop or department Style/NoSuchCop found in",
        ),
    ] {
        let nested = format!("{config}{QUIET}");
        let report = ruby_with(&[(".rubocop.yml", QUIET), (ENGINE, &nested)]).unwrap();
        let expected: Vec<&String> = plain
            .rules
            .iter()
            .filter(|rule| !below(rule) || config.contains("graphql"))
            .collect();
        assert_eq!(
            report.rules.iter().collect::<Vec<_>>(),
            expected,
            "{config}"
        );
        assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
        assert!(
            report.failed[0].starts_with(&format!("rubocop could not lint {ENGINE}: {reason}")),
            "{:?}",
            report.failed
        );
        assert_eq!(report.code, Some(2));
    }
}

#[test]
fn a_project_below_that_needs_a_missing_gem_keeps_its_excludes_and_is_named() {
    let shared = "AllCops:\n  NewCops: disable\n  SuggestExtensions: false\n  Exclude:\n    - db/*schema.rb\n";
    let api = "inherit_from: config/shared.yml\nplugins: rubocop-graphql\n";
    let web = "inherit_from: ../config/shared.yml\nplugins: rubocop-sequel\n";
    let dirty = "puts 1  \n";
    let Some(report) = ruby_with(&[
        (".rubocop.yml", QUIET),
        ("api/.rubocop.yml", api),
        ("api/Gemfile", ""),
        ("api/config/shared.yml", shared),
        ("api/db/schema.rb", dirty),
        ("api/lib/a.rb", dirty),
        ("my web/.config/.rubocop.yml", web),
        ("my web/Gemfile", ""),
        ("my web/config/shared.yml", shared),
        ("my web/lib/b.rb", dirty),
    ]) else {
        return;
    };
    let trailing: Vec<&str> = report
        .rules
        .iter()
        .filter_map(|rule| rule.strip_suffix(":1 rubocop/Layout/TrailingWhitespace"))
        .collect();
    assert!(trailing.contains(&"api/lib/a.rb"), "{:?}", report.rules);
    assert!(!trailing.contains(&"api/db/schema.rb"), "{trailing:?}");
    assert_eq!(report.failed.len(), 2, "{:?}", report.failed);
    for told in [
        "rubocop could not lint api/.rubocop.yml: rubocop-graphql did not load",
        "rubocop could not lint my web/.config/.rubocop.yml: rubocop-sequel did not load",
    ] {
        assert!(
            report.failed.iter().any(|failed| failed.starts_with(told)),
            "{:?}",
            report.failed
        );
    }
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

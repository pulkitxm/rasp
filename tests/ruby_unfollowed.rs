use std::path::PathBuf;
use std::process::{Command, Output};

const PLAIN: &str = "AllCops:\n  NewCops: disable\n";
const DOUBLE: &str =
    "AllCops:\n  NewCops: disable\nStyle/StringLiterals:\n  EnforcedStyle: double_quotes\n";
const SINGLE_QUOTED: &str = "# frozen_string_literal: true\n\nputs 'hi'\n";
#[cfg(unix)]
const DOUBLE_QUOTED: &str = "# frozen_string_literal: true\n\nputs \"hi\"\n";
const UGLY: &str = "# frozen_string_literal: true\n\nx  =  'hi'\nputs x\n";
const TIDY: &str = "# frozen_string_literal: true\n\nx = 'hi'\nputs x\n";
const ALLOW: &str = "[ruby]\nallow_unfollowed_settings = true\n";

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("a project");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let project = Self { _dir: dir, root };
        for (rel, text) in files {
            project.write(rel, text);
        }
        project
    }

    fn home(&self) -> PathBuf {
        self.root.parent().unwrap().join("home")
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.root.join(rel)).unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("RASP_RUNNING", "a task\n")
            .env("PATH", "")
            .env("HOME", self.home())
            .env("USERPROFILE", self.home())
            .env("RASP_NO_CACHE", "1")
            .env("NO_COLOR", "1")
            .env_remove("BUNDLE_GEMFILE")
            .env_remove("RASP_RUBOCOP")
            .env_remove("RUBOCOP_OPTS")
            .env_remove("GITHUB_ACTIONS");
        command
    }

    fn rasp(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
}

fn shown(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn assert_only_erb_was_left(output: &Output) {
    let text = shown(output);
    assert_eq!(output.status.code(), Some(0), "{text}");
    let warned: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("warning:"))
        .collect();
    assert_eq!(warned.len(), 1, "{text}");
    assert!(
        warned[0].ends_with("is completed by ERB, so it was left unformatted"),
        "{text}"
    );
}

const EVERY_COMMAND: [&[&str]; 5] = [
    &["lint", "."],
    &["lint", "a.rb"],
    &["lint", "--fix", "."],
    &["fmt", "--check", "."],
    &["fmt", "."],
];

#[test]
fn options_that_change_results_are_never_ignored() {
    for (file, variable, named) in [
        (
            Some("--config cfg/style.yml\n"),
            None,
            "--config in .rubocop",
        ),
        (
            Some("--format progress\n--only Style --except Style/For\n"),
            None,
            "--only and --except in .rubocop",
        ),
        (
            None,
            Some("--require ./cop.rb"),
            "--require in RUBOCOP_OPTS",
        ),
        (
            None,
            Some("--plugin=rubocop-rake"),
            "--plugin in RUBOCOP_OPTS",
        ),
    ] {
        let project = Project::new(&[
            (".rubocop.yml", PLAIN),
            ("cfg/style.yml", DOUBLE),
            ("a.rb", UGLY),
        ]);
        if let Some(options) = file {
            project.write(".rubocop", options);
        }
        for args in EVERY_COMMAND {
            let mut command = project.command(args);
            if let Some(options) = variable {
                _ = command.env("RUBOCOP_OPTS", options);
            }
            let output = command.output().unwrap();
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
            assert!(text.contains(named), "{args:?} {text}");
            assert!(
                text.contains("allow_unfollowed_settings"),
                "{args:?} {text}"
            );
            assert_eq!(project.read("a.rb"), UGLY, "{args:?}");
        }
    }
}

#[test]
fn each_folder_says_for_itself_whether_unfollowed_settings_are_accepted() {
    let project = Project::new(&[
        (".rubocop.yml", "require: rubocop-unknown-gem\n"),
        ("rasp.toml", ""),
        ("open/rasp.toml", ALLOW),
        ("open/a.rb", UGLY),
        ("strict/b.rb", UGLY),
    ]);
    for (args, fails) in [
        (["lint", "open"].as_slice(), false),
        (&["lint", "strict"], true),
        (&["lint", "."], true),
        (&["lint", "--fix", "."], true),
        (&["fmt", "."], true),
    ] {
        let output = project.rasp(args);
        let text = shown(&output);
        let is_strict = text.contains("not fully checked and are not rewritten");
        assert_eq!(is_strict, fails, "{args:?} {text}");
        assert_eq!(output.status.code() == Some(2), fails, "{args:?} {text}");
        assert_eq!(project.read("strict/b.rb"), UGLY, "{args:?}");
    }
    assert_eq!(project.read("open/a.rb"), TIDY);
}

#[test]
fn options_that_only_change_what_is_shown_are_ignored_quietly() {
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--format progress -D --extra-details --color\n"),
        ("a.rb", SINGLE_QUOTED),
    ]);
    let output = project
        .command(&["lint", "."])
        .env("RUBOCOP_OPTS", "--parallel --fail-level W")
        .output()
        .unwrap();
    let text = shown(&output);
    assert!(output.status.success(), "{text}");
    assert!(!text.contains(".rubocop"), "{text}");
    assert!(!text.contains("RUBOCOP_OPTS"), "{text}");
}

#[test]
fn the_setting_accepts_what_rasp_cannot_follow() {
    let project = Project::new(&[
        (".rubocop.yml", "require: ./cop.rb\n"),
        ("cop.rb", "puts 'loaded'\n"),
        (".rubocop", "--only Style\n"),
        ("a.rb", UGLY),
        ("rasp.toml", ALLOW),
    ]);
    for args in EVERY_COMMAND {
        let output = project.rasp(args);
        let text = shown(&output);
        assert_ne!(output.status.code(), Some(2), "{args:?} {text}");
        assert!(
            text.contains("allow_unfollowed_settings accepts"),
            "{args:?} {text}"
        );
        assert!(text.contains("./cop.rb"), "{args:?} {text}");
        assert!(text.contains("--only in .rubocop"), "{args:?} {text}");
    }
    assert!(project.read("a.rb").contains("x = 'hi'"));
}

#[test]
fn a_pattern_that_gives_up_leaves_its_file_unchecked_and_fails() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\nLayout/LineLength:\n  AllowedPatterns:\n    - '(?=a)(a|aa|b(?!c))+\\1$'\n",
        ),
        ("slow.rb", &format!("# {}!\nx  =  1\n", "a".repeat(200))),
        ("fine.rb", "x  =  1\n"),
    ]);
    for args in [&["lint", "."][..], &["fmt", "--check", "."], &["fmt", "."]] {
        let output = project.rasp(args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
        assert!(text.contains("slow.rb"), "{args:?} {text}");
        assert!(text.contains("took too long"), "{args:?} {text}");
    }
    assert!(project.read("slow.rb").ends_with("x  =  1\n"));
    assert_eq!(project.read("fine.rb"), "x = 1\n");
}

#[cfg(unix)]
#[test]
fn an_installed_rubocop_follows_the_options_that_the_built_in_cops_cannot() {
    let Some(official) = official() else {
        return;
    };
    for in_variable in [false, true] {
        let project = Project::new(&[
            (".rubocop.yml", PLAIN),
            ("cfg/style.yml", DOUBLE),
            ("a.rb", SINGLE_QUOTED),
        ]);
        if !in_variable {
            project.write(".rubocop", "--config cfg/style.yml\n");
        }
        let run = |args: &[&str]| {
            let mut command = project.command(args);
            _ = command
                .env("PATH", std::env::var_os("PATH").unwrap())
                .env("RASP_RUBOCOP", &official);
            if in_variable {
                _ = command.env("RUBOCOP_OPTS", "--config cfg/style.yml");
            }
            command.output().unwrap()
        };
        let output = run(&["lint", "."]);
        assert!(
            shown(&output).contains("Style/StringLiterals"),
            "{}",
            shown(&output)
        );
        let output = run(&["lint", "--fix", "."]);
        assert_eq!(project.read("a.rb"), DOUBLE_QUOTED, "{}", shown(&output));
        let output = run(&["fmt", "--check", "."]);
        assert!(output.status.success(), "{}", shown(&output));
    }
}

#[test]
fn a_layout_fix_that_changes_the_program_is_left_out_alone() {
    let source = "# frozen_string_literal: true\n\nx = \"a\" \\\n  'b'\ny  = 1\nputs x, y\n";
    for ends in ["\n", "\r\n"] {
        let project = Project::new(&[
            (
                ".rubocop.yml",
                "AllCops:\n  DisabledByDefault: true\nLayout/RedundantLineBreak:\n  Enabled: true\nLayout/ExtraSpacing:\n  Enabled: true\n",
            ),
            ("a.rb", &source.replace('\n', ends)),
        ]);
        let expected = source.replace("y  = 1", "y = 1");
        for _ in 0..2 {
            let output = project.rasp(&["lint", "--fix", "."]);
            let text = shown(&output);
            assert_eq!(project.read("a.rb"), expected, "{text}");
            assert!(text.contains("Layout/RedundantLineBreak"), "{text}");
        }
    }
}

#[cfg(unix)]
#[test]
fn ruby_behind_a_link_that_is_not_checked_is_named() {
    use std::os::unix::fs::symlink;

    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        ("lib/real.rb", UGLY),
        ("docs/readme.txt", "text\n"),
    ]);
    let outside = project.root.parent().unwrap().join("outside");
    std::fs::create_dir_all(outside.join("shared")).unwrap();
    std::fs::create_dir_all(outside.join("pages")).unwrap();
    std::fs::write(outside.join("linked.rb"), UGLY).unwrap();
    std::fs::write(outside.join("shared/deep.rb"), UGLY).unwrap();
    std::fs::write(outside.join("pages/index.html"), "<p></p>\n").unwrap();
    symlink(
        outside.join("linked.rb"),
        project.root.join("lib/linked.rb"),
    )
    .unwrap();
    symlink(outside.join("shared"), project.root.join("lib/shared")).unwrap();
    symlink(outside.join("pages"), project.root.join("lib/pages")).unwrap();
    symlink("real.rb", project.root.join("lib/inner.rb")).unwrap();

    let fmt = shown(&project.rasp(&["fmt", "--check", "."]));
    assert!(fmt.contains("skipped: lib/linked.rb (a link"), "{fmt}");
    assert!(fmt.contains("skipped: lib/shared (a link"), "{fmt}");
    assert!(!fmt.contains("lib/inner.rb"), "{fmt}");
    assert!(!fmt.contains("lib/pages"), "{fmt}");

    let lint = shown(&project.rasp(&["lint", "."]));
    assert!(lint.contains("skipped: lib/shared (a link"), "{lint}");
    assert!(!lint.contains("skipped: lib/linked.rb"), "{lint}");
    assert!(lint.contains("linked.rb\n"), "{lint}");
    assert!(!lint.contains("lib/inner.rb"), "{lint}");
    assert!(!lint.contains("lib/pages"), "{lint}");

    let narrowed = shown(&project.rasp(&["lint", "docs"]));
    assert!(!narrowed.contains("skipped:"), "{narrowed}");
}

#[test]
fn any_interpreter_that_rubocop_takes_for_ruby_is_checked() {
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        ("bin/truffle", "#!/usr/bin/truffleruby\nx  =  1\n"),
        ("bin/mac", "#!/usr/local/bin/macruby -w\nx  =  1\n"),
        ("bin/shell", "#!/bin/sh\nx  =  1\n"),
    ]);
    let out = shown(&project.rasp(&["fmt", "--check", "."]));
    assert!(out.contains("bin/truffle"), "{out}");
    assert!(out.contains("bin/mac"), "{out}");
    assert!(!out.contains("bin/shell"), "{out}");
}

#[cfg(unix)]
fn official() -> Option<PathBuf> {
    let official = std::env::var_os("RASP_PARITY_RUBOCOP").map(PathBuf::from);
    assert!(
        official.is_some() || std::env::var_os("CI").is_none(),
        "RASP_PARITY_RUBOCOP must point at the official RuboCop in CI"
    );
    official
}

#[cfg(unix)]
impl Project {
    fn with_rubocop_on_path(&self, args: &[&str], official: &std::path::Path) -> Command {
        let mut paths = vec![official.parent().unwrap().to_path_buf()];
        paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let mut command = self.command(args);
        _ = command.env("PATH", std::env::join_paths(paths).unwrap());
        command
    }
}

#[cfg(unix)]
#[test]
fn options_in_a_project_never_make_fmt_or_lint_write_more_than_asked() {
    let Some(official) = official() else {
        return;
    };
    let source = "s = \"a\"\ns << \"b\"\nputs s\n";

    let project = Project::new(&[(".rubocop.yml", PLAIN), ("a.rb", source)]);
    for options in ["--only Style", "-l"] {
        let output = project
            .with_rubocop_on_path(&["fmt", "."], &official)
            .env("RUBOCOP_OPTS", options)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
        assert_eq!(project.read("a.rb"), source);
    }

    for options in [
        "-DA --except Style/For\n",
        "--auto --except Style/For\n",
        "--fail-fast -x --except Style/For\n",
    ] {
        project.write(".rubocop", options);
        let output = project
            .with_rubocop_on_path(&["lint", "."], &official)
            .output()
            .unwrap();
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{options} {text}");
        assert!(text.contains("out of .rubocop"), "{options} {text}");
        assert_eq!(project.read("a.rb"), source, "{options}");
    }
}

#[cfg(unix)]
#[test]
fn a_config_that_an_option_names_is_found_and_never_cached() {
    let Some(official) = official() else {
        return;
    };
    let spaced = "AllCops:\n  NewCops: disable\nLayout/SpaceInsideArrayLiteralBrackets:\n  EnforcedStyle: space\n";
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        ("cfg/style.yml", PLAIN),
        ("lib/a.rb", "x = [1]\nputs x\n"),
    ]);
    let check = || {
        project
            .with_rubocop_on_path(&["fmt", "--check", "."], &official)
            .env("RUBOCOP_OPTS", "--config cfg/style.yml")
            .env_remove("RASP_NO_CACHE")
            .output()
            .unwrap()
    };
    let output = check();
    assert!(output.status.success(), "{}", shown(&output));
    project.write("cfg/style.yml", spaced);
    let output = check();
    assert_eq!(output.status.code(), Some(1), "{}", shown(&output));
}

#[test]
fn a_gap_in_the_setup_does_not_fail_excluded_files() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "plugins:\n  - rubocop-rails\nAllCops:\n  NewCops: disable\n  Exclude:\n    - db/**/*\n",
        ),
        ("db/schema.rb", "x  =  1\n"),
    ]);
    for args in [&["lint", "."][..], &["fmt", "--check", "."], &["fmt", "."]] {
        let output = project.rasp(args);
        assert!(output.status.success(), "{args:?} {}", shown(&output));
    }
    let output = project
        .command(&["fmt", "--stdin-filepath", "db/schema.rb"])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(project.read("db/schema.rb"), "x  =  1\n");
}

#[test]
fn a_pattern_that_gives_up_while_choosing_files_or_fixing_fails() {
    let name = format!("{}b.rb", "a".repeat(40));
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  Include:\n    - !ruby/regexp /^(a|a)*(?!x)zzz|b\\.rb$/\n",
        ),
        (name.as_str(), "x  =  1\n"),
    ]);
    for args in [&["lint", "."][..], &["fmt", "--check", "."], &["fmt", "."]] {
        let output = project.rasp(args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
        assert!(text.contains("took too long"), "{args:?} {text}");
    }

    let line = format!("x = \"{}!\"   \nputs x\n", "a".repeat(40));
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\nLayout/LineLength:\n  Max: 20\n  AllowedPatterns:\n    - !ruby/regexp /^x = \"(a|a?)+\\1$/\n",
        ),
        ("a.rb", line.as_str()),
    ]);
    let output = project.rasp(&["lint", "--fix", "."]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert_eq!(project.read("a.rb"), line, "{text}");
}

#[test]
fn the_options_file_of_the_project_counts_in_a_subfolder_too() {
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--except Layout\n"),
        ("lib/a.rb", "x  =  1\n"),
    ]);
    let output = project
        .command(&["fmt", "."])
        .current_dir(project.root.join("lib"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
    assert_eq!(project.read("lib/a.rb"), "x  =  1\n");
}

#[test]
fn options_about_printing_and_caching_do_not_fail() {
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (
            ".rubocop",
            "-DES -C false --form progress --profile --memory\n",
        ),
        ("a.rb", SINGLE_QUOTED),
    ]);
    for args in EVERY_COMMAND {
        let output = project.rasp(args);
        assert!(output.status.success(), "{args:?} {}", shown(&output));
    }
}

#[test]
fn another_locked_version_counts_when_the_project_asks_for_rubocop() {
    let transitive = "GEM\n  specs:\n    rubocop (1.81.7)\n    solargraph (0.50.0)\n      rubocop (~> 1.38)\n\nDEPENDENCIES\n  solargraph\n";
    let direct = "GEM\n  specs:\n    rubocop (1.81.7)\n\nDEPENDENCIES\n  rubocop (~> 1.81)\n";

    let project = Project::new(&[("Gemfile.lock", transitive), ("a.rb", SINGLE_QUOTED)]);
    let output = project.rasp(&["fmt", "--check", "."]);
    assert!(output.status.success(), "{}", shown(&output));

    let project = Project::new(&[("sub/Gemfile.lock", direct), ("sub/a.rb", SINGLE_QUOTED)]);
    let output = project.rasp(&["fmt", "--check", "."]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("sub/Gemfile.lock"), "{text}");
}

#[cfg(unix)]
#[test]
fn an_excluded_link_is_never_rewritten() {
    let project = Project::new(&[(
        ".rubocop.yml",
        "AllCops:\n  NewCops: disable\n  Exclude:\n    - conf.rb\n",
    )]);
    let outside = project.root.parent().unwrap().join("shared.rb");
    std::fs::write(&outside, UGLY).unwrap();
    std::os::unix::fs::symlink(&outside, project.root.join("conf.rb")).unwrap();
    for args in EVERY_COMMAND {
        if args.contains(&"a.rb") {
            continue;
        }
        let output = project.rasp(args);
        let text = shown(&output);
        assert!(output.status.success(), "{args:?} {text}");
        assert!(!text.contains("shared.rb"), "{args:?} {text}");
    }
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), UGLY);
}

#[cfg(unix)]
#[test]
fn an_options_file_in_a_subfolder_never_widens_what_fmt_does() {
    let Some(official) = official() else {
        return;
    };
    let source = "x = { :a => \"s\" }\nif x\n  puts \"a\"\nend\n";
    let project = Project::new(&[
        (
            "svc/.rubocop.yml",
            "require:\n  - ./cop.rb\nAllCops:\n  NewCops: disable\n",
        ),
        ("svc/cop.rb", "# frozen_string_literal: true\n"),
        ("svc/.rubocop", "--only Style\n"),
        ("svc/a.rb", source),
    ]);
    for args in [&["fmt", "."][..], &["fmt", "svc"], &["fmt", "svc/a.rb"]] {
        let output = project
            .with_rubocop_on_path(args, &official)
            .output()
            .unwrap();
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
        assert!(text.contains("--only in svc/.rubocop"), "{args:?} {text}");
        assert_eq!(project.read("svc/a.rb"), source, "{args:?}");
    }
}

const EXCLUDED_BY_A_SHARED_CONFIG: &str = "AllCops:\n  NewCops: disable\n  Exclude:\n    - x.rb\n";
#[cfg(unix)]
const COP: &str = "module RuboCop\n  module Cop\n    module Own\n      class Marker < Base\n        MSG = 'found by our own cop'\n        def on_new_investigation\n          add_global_offense(MSG)\n        end\n      end\n    end\n  end\nend\n";

#[test]
fn an_options_file_counts_for_the_project_it_lies_in() {
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--except Layout\n"),
        ("a.rb", UGLY),
        ("lib/b.rb", UGLY),
        ("api/.rubocop.yml", PLAIN),
        ("api/Gemfile", ""),
        ("api/lib/c.rb", UGLY),
        ("web/.rubocop.yml", PLAIN),
        ("web/Gemfile", ""),
        ("web/.rubocop", "--only Style\n"),
        ("web/lib/d.rb", UGLY),
    ]);
    for args in [&["lint", "."][..], &["fmt", "--check", "."]] {
        let text = shown(&project.rasp(args));
        assert!(text.contains("--except in .rubocop"), "{args:?} {text}");
        assert!(text.contains("--only in web/.rubocop"), "{args:?} {text}");
    }
    for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
        let output = project.rasp(args);
        assert_eq!(output.status.code(), Some(2), "{}", shown(&output));
        for path in ["a.rb", "lib/b.rb", "web/lib/d.rb"] {
            assert_eq!(project.read(path), UGLY, "{args:?} {path}");
        }
        assert_ne!(project.read("api/lib/c.rb"), UGLY, "{args:?}");
        project.write("api/lib/c.rb", UGLY);
    }
    for args in [&["lint", "api"][..], &["fmt", "--check", "api"]] {
        let output = project.rasp(args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(1), "{args:?} {text}");
        assert!(!text.contains("did not follow"), "{args:?} {text}");
    }
}

#[cfg(unix)]
#[test]
fn an_installed_rubocop_reads_the_options_of_each_project() {
    let Some(official) = official() else {
        return;
    };
    let files = [
        (".rubocop.yml", PLAIN),
        (".rubocop", "--require ./cop.rb\n"),
        ("cop.rb", COP),
        ("lib/.rubocop.yml", PLAIN),
        ("lib/a.rb", UGLY),
        ("api/.rubocop.yml", PLAIN),
        ("api/Gemfile", ""),
        (
            "api/.rubocop",
            "--except Style/StringLiterals,Style/FrozenStringLiteralComment,Layout/ExtraSpacing\n",
        ),
        ("api/lib/b.rb", DOUBLE_QUOTED),
        ("api/lib/spaced.rb", "x  = [ 1 ]\nputs x\n"),
    ];
    let run = |args: &[&str]| {
        let project = Project::new(&files);
        let output = project
            .with_rubocop_on_path(args, &official)
            .output()
            .unwrap();
        let text = shown(&output);
        assert_ne!(output.status.code(), Some(2), "{args:?} {text}");
        (project, text)
    };
    let (_project, text) = run(&["lint", "."]);
    assert!(text.contains("found by our own cop"), "{text}");
    assert!(text.contains("Layout/ExtraSpacing"), "{text}");
    assert!(
        text.contains("Layout/SpaceInsideArrayLiteralBrackets"),
        "{text}"
    );
    assert!(!text.contains("api/lib/b.rb"), "{text}");
    for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
        let (project, _) = run(args);
        assert_eq!(project.read("lib/a.rb"), TIDY, "{args:?}");
        assert_eq!(project.read("api/lib/b.rb"), DOUBLE_QUOTED, "{args:?}");
        assert_eq!(
            project.read("api/lib/spaced.rb"),
            "x  = [1]\nputs x\n",
            "{args:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn options_never_make_fmt_rewrite_a_file_that_its_folder_excludes() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--except Style/For\n"),
        ("api/.rubocop.yml", "inherit_from: config/shared.yml\n"),
        ("api/config/shared.yml", EXCLUDED_BY_A_SHARED_CONFIG),
        ("api/x.rb", UGLY),
        ("api/y.rb", UGLY),
    ]);
    for path in [".", "api/x.rb"] {
        let output = project
            .with_rubocop_on_path(&["fmt", path], &official)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", shown(&output));
        assert_eq!(project.read("api/x.rb"), UGLY, "{path}");
    }
    assert_ne!(project.read("api/y.rb"), UGLY);
}

fn formatted_from_stdin(mut command: Command, text: &str) -> String {
    let mut child = command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), text.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", shown(&output));
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_path_that_goes_up_finds_the_same_excludes() {
    let project = Project::new(&[
        ("api/.rubocop.yml", "inherit_from: config/shared.yml\n"),
        ("api/config/shared.yml", EXCLUDED_BY_A_SHARED_CONFIG),
        ("api/x.rb", UGLY),
        ("other/a.txt", ""),
    ]);
    for (path, expected) in [("../api/x.rb", UGLY), ("../api/y.rb", TIDY)] {
        let mut command = project.command(&["fmt", "--stdin-filepath", path]);
        _ = command.current_dir(project.root.join("other"));
        assert_eq!(formatted_from_stdin(command, UGLY), expected, "{path}");
    }
}

#[test]
fn an_exclude_of_a_config_outside_the_repository_counts_from_the_folder_of_the_file() {
    let project = Project::new(&[
        (".rubocop.yml", "inherit_from: shared.yml\n"),
        ("shared.yml", EXCLUDED_BY_A_SHARED_CONFIG),
        ("sub/.git/HEAD", ""),
        ("sub/x.rb", UGLY),
        ("sub/deep/x.rb", UGLY),
        ("sub/deep/y.rb", UGLY),
    ]);
    let output = project.command(&["fmt", "."]).output().unwrap();
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(project.read("sub/x.rb"), UGLY);
    assert_eq!(project.read("sub/deep/x.rb"), UGLY);
    assert_ne!(project.read("sub/deep/y.rb"), UGLY);
}

#[cfg(unix)]
#[test]
fn an_excluded_file_with_a_star_in_its_name_is_never_rewritten() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (".rubocop.yml", "inherit_from: shared.yml\n"),
        (
            "shared.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - gen/**/*\n",
        ),
        ("gen/a*b.rb", UGLY),
    ]);
    let output = project
        .command(&["fmt", "."])
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("RASP_RUBOCOP", &official)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(project.read("gen/a*b.rb"), UGLY);
}

#[cfg(unix)]
#[test]
fn a_path_that_goes_up_keeps_the_names_of_links_below() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - link/**/*\n",
        ),
        ("other/a.txt", ""),
    ]);
    let outside = project.root.parent().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("x.rb"), UGLY).unwrap();
    std::os::unix::fs::symlink(&outside, project.root.join("link")).unwrap();
    let mut command = project.command(&["fmt", "--stdin-filepath", "../link/x.rb"]);
    _ = command.current_dir(project.root.join("other"));
    assert_eq!(formatted_from_stdin(command, UGLY), UGLY);
}

#[cfg(unix)]
#[test]
fn options_in_the_environment_leave_each_project_to_its_own_files() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - api/**/*\n",
        ),
        (".rubocop", "--only Style/StringLiterals\n"),
        ("api/.rubocop.yml", PLAIN),
        ("api/Gemfile", ""),
        ("api/a.rb", "x  =  \"hi\"\nputs x\n"),
    ]);
    let run = |args: &[&str]| {
        let mut command = project.with_rubocop_on_path(args, &official);
        _ = command.env("RUBOCOP_OPTS", "--except Style/For");
        command.output().unwrap()
    };
    let output = run(&["fmt", "--check", "."]);
    assert_eq!(output.status.code(), Some(1), "{}", shown(&output));
    let output = run(&["fmt", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(project.read("api/a.rb"), "x = \"hi\"\nputs x\n");
}

#[test]
fn a_harmless_options_file_hides_no_other() {
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--except Layout/ExtraSpacing\n"),
        ("lib/.rubocop.yml", PLAIN),
        ("lib/.rubocop", "--format progress\n"),
        ("lib/a.rb", UGLY),
    ]);
    for args in [&["fmt", "lib"][..], &["lint", "lib"]] {
        let output = project.rasp(args);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
        assert!(text.contains("--except in .rubocop"), "{args:?} {text}");
        assert_eq!(project.read("lib/a.rb"), UGLY, "{args:?}");
    }
}

#[cfg(unix)]
#[test]
fn excludes_that_only_ruby_can_read_hold_in_every_folder() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        ("api/.rubocop.yml", "inherit_from: config/shared.yml\n"),
        (
            "api/config/shared.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n<% %w[x.rb gen/**/*].each do |path| %>    - <%= path.inspect %>\n<% end %>",
        ),
        ("api/x.rb", UGLY),
        ("api/gen/a*b.rb", UGLY),
        ("api/y.rb", UGLY),
        ("api/a*b.rb", UGLY),
    ]);
    for options in [None, Some("--except Style/For\n")] {
        if let Some(options) = options {
            project.write(".rubocop", options);
        }
        for path in ["api/y.rb", "api/a*b.rb"] {
            project.write(path, UGLY);
        }
        let output = project
            .with_rubocop_on_path(&["fmt", "."], &official)
            .output()
            .unwrap();
        assert_only_erb_was_left(&output);
        for path in ["api/x.rb", "api/gen/a*b.rb"] {
            assert_eq!(project.read(path), UGLY, "{options:?} {path}");
        }
        for path in ["api/y.rb", "api/a*b.rb"] {
            assert_eq!(project.read(path), TIDY, "{options:?} {path}");
        }
    }
}

#[test]
fn options_in_the_home_folder_do_not_count_for_a_project_below() {
    let project = Project::new(&[]);
    let work = project.home().join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(project.home().join(".rubocop"), "--except Style/For\n").unwrap();
    std::fs::write(work.join("a.rb"), UGLY).unwrap();
    let output = project
        .command(&["fmt", "."])
        .current_dir(&work)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(std::fs::read_to_string(work.join("a.rb")).unwrap(), TIDY);
}

#[test]
fn options_that_drop_the_excludes_leave_no_file_out_silently() {
    for option in ["--config ci.yml", "--force-default-config"] {
        let project = Project::new(&[
            (
                ".rubocop.yml",
                "AllCops:\n  NewCops: disable\n  Exclude:\n    - legacy/**/*\n",
            ),
            ("ci.yml", PLAIN),
            (".rubocop", option),
            ("legacy/a.rb", UGLY),
        ]);
        let name = option.split(' ').next().unwrap();
        for args in [
            &["lint", "legacy"][..],
            &["fmt", "--check", "legacy"],
            &["fmt", "."],
        ] {
            let output = project.rasp(args);
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
            let named = format!("{name} in .rubocop");
            assert!(text.contains(&named), "{args:?} {text}");
            assert_eq!(project.read("legacy/a.rb"), UGLY, "{args:?}");
        }
    }
}

#[cfg(unix)]
#[test]
fn an_installed_rubocop_takes_excludes_from_the_config_that_an_option_names() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - legacy/**/*\n",
        ),
        (
            "ci.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - lib/**/*\n",
        ),
        (".rubocop", "--config ci.yml\n"),
        ("legacy/a.rb", UGLY),
        ("lib/a.rb", UGLY),
    ]);
    let run = |args: &[&str]| {
        project
            .with_rubocop_on_path(args, &official)
            .output()
            .unwrap()
    };
    let output = run(&["lint", "."]);
    let text = shown(&output);
    assert!(text.contains("legacy/a.rb"), "{text}");
    assert!(!text.contains("lib/a.rb"), "{text}");
    let output = run(&["fmt", "--check", "."]);
    assert_eq!(output.status.code(), Some(1), "{}", shown(&output));
    let output = run(&["fmt", "."]);
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(project.read("legacy/a.rb"), TIDY);
    assert_eq!(project.read("lib/a.rb"), UGLY);
}

#[cfg(unix)]
#[test]
fn a_star_in_a_name_changes_nothing_for_the_file_or_its_neighbors() {
    let Some(official) = official() else {
        return;
    };
    let files = [
        (".rubocop.yml", PLAIN),
        ("lib/.rubocop", "--except Layout\n"),
        ("lib/a*b.rb", UGLY),
        ("lib/c.rb", UGLY),
        ("[app]/a*b.rb", UGLY),
        ("[app]/aXb.rb", UGLY),
    ];
    for is_installed in [false, true] {
        let project = Project::new(&files);
        let output = if is_installed {
            project
                .command(&["fmt", "."])
                .env("PATH", std::env::var_os("PATH").unwrap())
                .env("RASP_RUBOCOP", &official)
                .output()
                .unwrap()
        } else {
            project.rasp(&["fmt", "."])
        };
        assert!(output.status.success(), "{}", shown(&output));
        for (path, _) in &files[2..] {
            assert_eq!(project.read(path), TIDY, "{is_installed} {path}");
        }
    }
}

#[cfg(unix)]
#[test]
fn options_of_the_current_folder_never_reach_another_project() {
    let Some(official) = official() else {
        return;
    };
    let source = "x  =  \"hi\"\nputs x\n";
    let project = Project::new(&[
        ("web/.rubocop.yml", PLAIN),
        ("web/Gemfile", ""),
        ("web/.rubocop", "--only Style\n"),
        ("api/.rubocop.yml", PLAIN),
        ("api/Gemfile", ""),
        ("api/a.rb", source),
        ("lib/.rubocop.yml", PLAIN),
        ("lib/a.rb", source),
    ]);
    for path in ["api/a.rb", "lib/a.rb"] {
        let output = project
            .with_rubocop_on_path(&["fmt", &format!("../{path}")], &official)
            .current_dir(project.root.join("web"))
            .env("RUBOCOP_OPTS", "--except Style/For")
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", shown(&output));
        assert_eq!(project.read(path), "x = \"hi\"\nputs x\n");
    }
}

#[cfg(unix)]
#[test]
fn asking_for_excludes_neither_follows_nor_obeys_the_options_there() {
    let Some(official) = official() else {
        return;
    };
    for options in [
        "--display-time --debug\n",
        "--server\n",
        "--auto-gen-config\n",
        "--regenerate-todo\n",
    ] {
        let project = Project::new(&[
            (".rubocop.yml", PLAIN),
            (".rubocop", "--except Style/For\n"),
            ("api/.rubocop.yml", "inherit_from: config/shared.yml\n"),
            ("api/.rubocop", options),
            (
                "api/config/shared.yml",
                "AllCops:\n  NewCops: disable\n  Exclude:\n<% %w[x.rb].each do |path| %>    - <%= path %>\n<% end %>",
            ),
            ("api/x.rb", UGLY),
            ("api/y.rb", UGLY),
        ]);
        let output = project
            .with_rubocop_on_path(&["fmt", "."], &official)
            .output()
            .unwrap();
        assert_only_erb_was_left(&output);
        assert_eq!(project.read("api/x.rb"), UGLY, "{options}");
        assert_eq!(project.read("api/y.rb"), TIDY, "{options}");
        assert!(!project.root.join("api/.rubocop_todo.yml").exists());
        assert_eq!(
            project.read("api/.rubocop.yml"),
            "inherit_from: config/shared.yml\n"
        );
    }
}

#[cfg(unix)]
#[test]
fn relative_paths_in_the_environment_count_from_the_project() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        ("cop.rb", COP),
        (
            "api/.rubocop.yml",
            "require: ./own.rb\nAllCops:\n  NewCops: disable\n  Exclude:\n    - x.rb\n",
        ),
        ("api/own.rb", "# frozen_string_literal: true\n"),
        ("api/x.rb", UGLY),
        ("api/y.rb", UGLY),
    ]);
    let output = project
        .with_rubocop_on_path(&["fmt", "."], &official)
        .env("RUBOCOP_OPTS", "--require ./cop.rb")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(project.read("api/x.rb"), UGLY);
    assert_eq!(project.read("api/y.rb"), TIDY);
}

#[cfg(unix)]
#[test]
fn a_failing_rubocop_never_brings_back_what_the_nearest_config_excludes() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - legacy/**/*\n",
        ),
        (".rubocop", "--config ci.yml\n"),
        ("ci.yml", "AllCops: [\n"),
        ("rasp.toml", ALLOW),
        ("legacy/a.rb", UGLY),
        ("a.rb", UGLY),
    ]);
    let run = |args: &[&str]| {
        let mut command = project.with_rubocop_on_path(args, &official);
        shown(&command.output().unwrap())
    };
    let text = run(&["lint", "--fix", "."]);
    assert_eq!(project.read("legacy/a.rb"), UGLY, "{text}");
    assert_eq!(project.read("a.rb"), TIDY, "{text}");
    project.write("ci.yml", PLAIN);
    let text = run(&["lint", "."]);
    assert!(text.contains("legacy/a.rb"), "{text}");
    assert!(!text.contains("did not follow"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_link_is_named_when_an_option_replaces_the_config_that_excludes_it() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - conf.rb\n",
        ),
        (".rubocop", "--config ci.yml\n"),
        ("ci.yml", PLAIN),
    ]);
    let outside = project.root.parent().unwrap().join("shared.rb");
    std::fs::write(&outside, UGLY).unwrap();
    std::os::unix::fs::symlink(&outside, project.root.join("conf.rb")).unwrap();
    let output = project.rasp(&["lint", "."]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("--config in .rubocop"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_star_in_the_name_of_an_unsaved_file_is_an_error() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[(".rubocop.yml", PLAIN)]);
    let output = project
        .command(&["fmt", "--stdin-filepath", "new*b.rb"])
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("RASP_RUBOCOP", &official)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("for a pattern"), "{text}");
}

#[test]
fn ignoring_the_excludes_of_parents_keeps_those_of_the_nearest_config() {
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - legacy/**/*\n    - api/a.rb\n",
        ),
        (".rubocop", "--ignore-parent-exclusion\n"),
        ("legacy/a.rb", UGLY),
        (
            "api/.rubocop.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - b.rb\n",
        ),
        ("api/a.rb", UGLY),
        ("api/b.rb", UGLY),
    ]);
    for args in [&["lint"][..], &["fmt", "--check"]] {
        for (path, code) in [("legacy/a.rb", 0), ("api/b.rb", 0), ("api/a.rb", 2)] {
            let output = project.rasp(&[args, &[path]].concat());
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(code), "{args:?} {path} {text}");
        }
    }
    project.write(
        "api/.rubocop.yml",
        "AllCops:\n  NewCops: disable\n  Include:\n    - lib/**/*.rb\n",
    );
    let output = project.rasp(&["lint", "api/a.rb"]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("--ignore-parent-exclusion"), "{text}");
}

#[cfg(unix)]
const EXCLUDED_BY_RUBY: &str = "AllCops:\n  NewCops: disable\n  Exclude:\n<% %w[x.rb].each do |path| %>    - <%= path %>\n<% end %>";

#[cfg(unix)]
struct StopServer<'a> {
    rubocop: &'a std::path::Path,
    cache: &'a std::path::Path,
    folder: &'a std::path::Path,
}

#[cfg(unix)]
impl Drop for StopServer<'_> {
    fn drop(&mut self) {
        drop(
            Command::new(self.rubocop)
                .arg("--stop-server")
                .env("RUBOCOP_CACHE_ROOT", self.cache)
                .env_remove("RUBOCOP_OPTS")
                .current_dir(self.folder)
                .output(),
        );
    }
}

#[cfg(unix)]
#[test]
fn asking_for_excludes_leaves_a_running_server_alone() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--except Style/For\n"),
        ("api/.rubocop.yml", "inherit_from: config/shared.yml\n"),
        ("api/config/shared.yml", EXCLUDED_BY_RUBY),
        ("api/x.rb", UGLY),
        ("api/y.rb", UGLY),
        ("rasp.toml", ALLOW),
    ]);
    let cache = project.home().join("cache");
    let folder = project.root.join("api");
    let server = |argument: &str| {
        let output = Command::new(&official)
            .arg(argument)
            .env("HOME", project.home())
            .env("RUBOCOP_CACHE_ROOT", &cache)
            .env_remove("RUBOCOP_OPTS")
            .current_dir(&folder)
            .output()
            .unwrap();
        shown(&output)
    };
    let stopper = StopServer {
        rubocop: &official,
        cache: &cache,
        folder: &folder,
    };
    let started = server("--start-server");
    let status = server("--server-status");
    assert!(status.contains("is running"), "{started} {status}");
    for options in ["--color\n", "--server\n"] {
        project.write("api/.rubocop", options);
        project.write("api/y.rb", UGLY);
        let output = project
            .with_rubocop_on_path(&["fmt", "."], &official)
            .env("RUBOCOP_CACHE_ROOT", &cache)
            .output()
            .unwrap();
        assert_only_erb_was_left(&output);
        assert_eq!(project.read("api/x.rb"), UGLY, "{options}");
        assert_eq!(project.read("api/y.rb"), TIDY, "{options}");
        let status = server("--server-status");
        assert!(status.contains("is running"), "{options} {status}");
    }
    drop(stopper);
    let status = server("--server-status");
    assert!(status.contains("is not running"), "{status}");
}

#[cfg(unix)]
#[test]
fn excludes_hold_through_a_link_and_beside_a_name_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt as _;

    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--except Style/For\n"),
        ("api/.rubocop.yml", "inherit_from: config/shared.yml\n"),
        ("api/config/shared.yml", EXCLUDED_BY_RUBY),
        ("api/x.rb", UGLY),
        ("api/y.rb", UGLY),
    ]);
    let link = project.root.parent().unwrap().join("li*nk");
    std::os::unix::fs::symlink(&project.root, &link).unwrap();
    for (name, expected) in [("api/x.rb", UGLY), ("api/new.rb", TIDY)] {
        let path = link.join(name);
        let args = ["fmt", "--stdin-filepath", path.to_str().unwrap()];
        let command = project.with_rubocop_on_path(&args, &official);
        assert_eq!(formatted_from_stdin(command, UGLY), expected, "{name}");
    }
    let odd = std::ffi::OsStr::from_bytes(b"b\xff.rb");
    if std::fs::write(project.root.join("api").join(odd), UGLY).is_err() {
        return;
    }
    let output = project
        .with_rubocop_on_path(&["fmt", "."], &official)
        .output()
        .unwrap();
    assert_eq!(project.read("api/x.rb"), UGLY, "{}", shown(&output));
    assert_eq!(project.read("api/y.rb"), TIDY, "{}", shown(&output));
}

#[cfg(unix)]
#[test]
fn a_rubocop_that_never_says_what_is_excluded_is_a_timeout() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--except Style/For\n"),
        ("api/.rubocop.yml", "inherit_from: config/shared.yml\n"),
        (
            "api/config/shared.yml",
            &format!("<% sleep 60 %>{EXCLUDED_BY_RUBY}"),
        ),
        ("api/x.rb", UGLY),
        ("rasp.toml", &format!("[limits]\ntimeout = 3\n\n{ALLOW}")),
    ]);
    let output = project
        .with_rubocop_on_path(&["fmt", "."], &official)
        .output()
        .unwrap();
    let text = shown(&output);
    assert!(text.contains("timed out after 3s"), "{text}");
    assert_eq!(project.read("api/x.rb"), UGLY, "{text}");
}

#[cfg(unix)]
#[test]
fn excludes_hold_in_a_folder_that_the_locale_cannot_name() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--except Style/For\n"),
        ("é/.rubocop.yml", EXCLUDED_BY_RUBY),
        ("é/x.rb", UGLY),
        ("é/y.rb", UGLY),
    ]);
    let output = project
        .with_rubocop_on_path(&["fmt", "é"], &official)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert_only_erb_was_left(&output);
    assert_eq!(project.read("é/x.rb"), UGLY);
    assert_eq!(project.read("é/y.rb"), TIDY);
}

#[cfg(unix)]
#[test]
fn a_tilde_in_a_name_is_no_home_folder() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (".rubocop.yml", PLAIN),
        (".rubocop", "--except Style/For\n"),
        (
            "api/.rubocop.yml",
            &EXCLUDED_BY_RUBY.replace("x.rb", "~/x.rb"),
        ),
        ("api/~/x.rb", UGLY),
        ("api/~old.rb", UGLY),
        ("api/y.rb", UGLY),
    ]);
    let output = project
        .with_rubocop_on_path(&["fmt", "api"], &official)
        .output()
        .unwrap();
    assert_only_erb_was_left(&output);
    assert_eq!(project.read("api/~/x.rb"), UGLY);
    assert_eq!(project.read("api/~old.rb"), TIDY);
    assert_eq!(project.read("api/y.rb"), TIDY);
}

#[cfg(unix)]
#[test]
fn asking_for_excludes_reads_shared_configs_from_the_cache_of_the_user() {
    let Some(official) = official() else {
        return;
    };
    for in_variable in [false, true] {
        let project = Project::new(&[
            (".rubocop.yml", PLAIN),
            (".rubocop", "--except Style/For\n"),
            (
                "api/.rubocop.yml",
                &EXCLUDED_BY_RUBY.replace(
                    "%w[x.rb]",
                    "File.write(ENV.fetch('SEEN'), ENV['RUBOCOP_CACHE_ROOT'].inspect); %w[x.rb]",
                ),
            ),
            ("api/x.rb", UGLY),
        ]);
        let seen = project.root.parent().unwrap().join("seen");
        let cache = project.home().join("own cache");
        let mut command = project.with_rubocop_on_path(&["fmt", "api"], &official);
        _ = command.env("SEEN", &seen).env_remove("RUBOCOP_CACHE_ROOT");
        if in_variable {
            _ = command.env("RUBOCOP_CACHE_ROOT", &cache);
        }
        let output = command.output().unwrap();
        assert_only_erb_was_left(&output);
        assert_eq!(project.read("api/x.rb"), UGLY);
        let expected = if in_variable {
            format!("{:?}", cache.to_str().unwrap())
        } else {
            "nil".to_owned()
        };
        assert_eq!(std::fs::read_to_string(&seen).unwrap(), expected);
    }
}

#[test]
fn ignoring_parents_counts_for_files_with_a_rubocop_config_only() {
    let excludes_legacy = "AllCops:\n  NewCops: disable\n  Exclude:\n    - legacy/**/*\n";
    let excludes_a = "AllCops:\n  NewCops: disable\n  Exclude:\n    - a.rb\n";
    for (root, nested, config) in [
        (
            (".standard.yml", "ignore:\n  - legacy/**/*\n"),
            "legacy/.standard.yml",
            "parallel: false\n",
        ),
        (
            (".rubocop.yml", excludes_legacy),
            "legacy/.standard.yml",
            "parallel: false\n",
        ),
        (
            (".standard.yml", "ignore:\n  - legacy/**/*\n"),
            "legacy/.standard.yml",
            "a: [\n",
        ),
        (
            (".standard.yml", "parallel: false\n"),
            "legacy/.rubocop.yml",
            excludes_a,
        ),
    ] {
        let project = Project::new(&[
            root,
            (nested, config),
            (".rubocop", "--ignore-parent-exclusion\n"),
            ("legacy/a.rb", UGLY),
            ("rasp.toml", &format!("{ALLOW}[rules]\nyaml = \"off\"\n")),
        ]);
        for args in [&["lint", "."][..], &["lint", "--fix", "legacy/a.rb"]] {
            let output = project.rasp(args);
            let text = shown(&output);
            assert!(output.status.success(), "{nested} {text}");
            assert!(!text.contains("legacy/a.rb"), "{nested} {text}");
            assert_eq!(project.read("legacy/a.rb"), UGLY, "{nested} {text}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_config_in_a_folder_that_is_not_utf8_is_an_error() {
    use std::os::unix::ffi::OsStrExt as _;

    let project = Project::new(&[(".rubocop.yml", PLAIN), ("a.rb", TIDY)]);
    let odd = project.root.join(std::ffi::OsStr::from_bytes(b"q\xff"));
    if std::fs::create_dir_all(&odd).is_err() {
        return;
    }
    let file = odd.join("x.rb");
    std::fs::write(&file, TIDY).unwrap();
    assert!(project.rasp(&["fmt", "--check", "."]).status.success());
    std::fs::write(&file, UGLY).unwrap();
    let excludes = "AllCops:\n  NewCops: disable\n  Exclude:\n    - '**/x.rb'\n";
    for (config, text) in [
        (".rubocop.yml", excludes),
        (".rubocop.yml", PLAIN),
        (".standard.yml", "ignore:\n  - '**/x.rb'\n"),
    ] {
        let config = odd.join(config);
        std::fs::write(&config, text).unwrap();
        for args in [
            &["fmt", "."][..],
            &["fmt", "--check", "."],
            &["lint", "."],
            &["lint", "--fix", "."],
        ] {
            assert_refused(&project, args, &file);
        }
        std::fs::remove_file(&config).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn a_config_that_cannot_be_read_never_gives_way_to_the_one_above() {
    use std::os::unix::ffi::OsStrExt as _;

    let excludes = "AllCops:\n  NewCops: disable\n  Exclude:\n    - '**/x.rb'\n";
    let ignores = "ignore:\n  - '**/x.rb'\n";
    let option = "--ignore-parent-exclusion\n";
    for (files, own, is_left_out) in [
        (&[(".rubocop.yml", excludes)][..], ".rubocop.yml", true),
        (
            &[(".rubocop.yml", PLAIN), ("mid/.rubocop.yml", excludes)],
            ".rubocop.yml",
            false,
        ),
        (
            &[(".rubocop.yml", excludes), (".rubocop", option)],
            ".rubocop.yml",
            false,
        ),
        (
            &[(".standard.yml", ignores), (".rubocop", option)],
            ".rubocop.yml",
            false,
        ),
        (
            &[(".rubocop.yml", excludes), (".rubocop", option)],
            ".standard.yml",
            true,
        ),
    ] {
        let project = Project::new(files);
        let odd = project
            .root
            .join("mid")
            .join(std::ffi::OsStr::from_bytes(b"q\xff"));
        if std::fs::create_dir_all(&odd).is_err() {
            return;
        }
        let file = odd.join("x.rb");
        std::fs::write(&file, UGLY).unwrap();
        std::fs::write(odd.join(own), "").unwrap();
        assert_refused(&project, &["fmt", "."], &file);
        for args in [&["lint", "."][..], &["lint", "--fix", "."]] {
            if is_left_out {
                let output = project.rasp(args);
                let text = shown(&output);
                assert!(output.status.success(), "{files:?} {args:?} {text}");
                assert_eq!(std::fs::read_to_string(&file).unwrap(), UGLY, "{text}");
            } else {
                assert_refused(&project, args, &file);
            }
        }
    }
}

#[cfg(unix)]
fn assert_refused(project: &Project, args: &[&str], file: &std::path::Path) {
    let mut commands = vec![project.command(args)];
    if let Some(official) = official() {
        commands.push(project.with_rubocop_on_path(args, &official));
    }
    for mut command in commands {
        let output = command.output().unwrap();
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
        assert!(text.contains("is not valid UTF-8"), "{args:?} {text}");
        assert_eq!(std::fs::read_to_string(file).unwrap(), UGLY, "{text}");
    }
}

#[cfg(unix)]
#[test]
fn a_config_that_cannot_be_read_counts_in_a_project_of_its_own_and_beside_one() {
    use std::os::unix::ffi::OsStrExt as _;

    let includes = "AllCops:\n  NewCops: disable\n  Include:\n    - 'app/**/*.rb'\n";
    let odd = std::ffi::OsStr::from_bytes(b"q\xff");
    let project = Project::new(&[(".rubocop.yml", includes), ("own/Gemfile", "")]);
    let own = project.root.join(odd);
    let beside = project.root.join("other").join(odd);
    for folder in [&own, &beside] {
        if std::fs::create_dir_all(folder).is_err() {
            return;
        }
        std::fs::write(folder.join(".rubocop.yml"), PLAIN).unwrap();
        std::fs::write(folder.join("x.rb"), UGLY).unwrap();
    }
    std::fs::write(own.join("Gemfile"), "").unwrap();
    assert_refused(&project, &["lint", "."], &own.join("x.rb"));
    std::fs::remove_dir_all(&own).unwrap();
    project.write("own/.rubocop.yml", PLAIN);
    project.write(".rubocop.yml", PLAIN);
    for args in [&["lint", "../other"][..], &["lint", "--fix", "../other"]] {
        let mut command = project.command(args);
        let output = command.current_dir(project.root.join("own")).output();
        let text = shown(&output.unwrap());
        assert!(text.contains("is not valid UTF-8"), "{args:?} {text}");
        let kept = std::fs::read_to_string(beside.join("x.rb")).unwrap();
        assert_eq!(kept, UGLY, "{args:?} {text}");
    }
}

#[cfg(unix)]
#[test]
fn a_config_above_the_repository_in_a_folder_that_is_not_utf8_is_an_error() {
    use std::os::unix::ffi::OsStrExt as _;

    let project = Project::new(&[]);
    let odd = project.root.join(std::ffi::OsStr::from_bytes(b"q\xff"));
    let repository = odd.join("repo");
    if std::fs::create_dir_all(repository.join(".git")).is_err() {
        return;
    }
    let file = repository.join("x.rb");
    std::fs::write(&file, UGLY).unwrap();
    std::fs::write(odd.join(".rubocop.yml"), PLAIN).unwrap();
    for args in [&["fmt", "."][..], &["lint", "."]] {
        let output = project
            .command(args)
            .current_dir(&repository)
            .output()
            .unwrap();
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
        assert!(text.contains(".rubocop.yml"), "{args:?} {text}");
        assert!(text.contains("is not valid UTF-8"), "{args:?} {text}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), UGLY, "{text}");
    }
    std::fs::write(repository.join("Gemfile"), "").unwrap();
    let output = project
        .command(&["fmt", "."])
        .current_dir(&repository)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", shown(&output));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), TIDY);
}

#[test]
fn a_nested_standard_configuration_keeps_the_excludes_of_rubocop_above() {
    let text = "puts [1,2]\n";
    let formatted = "puts [1, 2]\n";
    let excludes = "AllCops:\n  NewCops: disable\n  Exclude:\n    - api/old/**/*\n";
    let with_a_missing_gem = format!("inherit_gem:\n  no-such-gem: rubocop.yml\n{excludes}");
    let shared = "inherit_from: config/shared.yml\n";
    let inherits = "inherit_gem:\n  no-such-gem: rubocop.yml\ninherit_from: .rubocop_*.yml\n";
    for (config, gemfile) in [
        (excludes, "NOTES"),
        (excludes, "api/Gemfile"),
        (&with_a_missing_gem, "NOTES"),
        (inherits, "NOTES"),
        (shared, "NOTES"),
    ] {
        for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
            let project = Project::new(&[
                (".rubocop.yml", config),
                (".rubocop_todo.yml", excludes),
                ("config/shared.yml", excludes),
                (gemfile, ""),
                ("api/.standard.yml", "parallel: false\n"),
                ("api/a.rb", text),
                ("api/old/a.rb", text),
            ]);
            let mut command = project.command(args);
            let output = command.current_dir(project.root.join("api")).output();
            let output = shown(&output.unwrap());
            assert_eq!(project.read("api/old/a.rb"), text, "{args:?} {output}");
            assert_eq!(project.read("api/a.rb"), formatted, "{args:?} {output}");
        }
    }
}

#[test]
fn a_standard_configuration_follows_no_rubocop_config_outside_its_repository() {
    let text = "puts [1,2]\n";
    let excludes = "AllCops:\n  Exclude:\n    - '**/a.rb'\n";
    let project = Project::new(&[(".standard.yml", "parallel: false\n"), ("a.rb", text)]);
    let above = project.root.parent().unwrap().join(".rubocop.yml");
    std::fs::write(above, excludes).unwrap();
    std::fs::create_dir_all(project.home()).unwrap();
    std::fs::write(project.home().join(".rubocop.yml"), excludes).unwrap();
    for args in [&["fmt", "--check", "."][..], &["lint", "."]] {
        let output = project.rasp(args);
        assert!(
            shown(&output).contains("a.rb"),
            "{args:?} {}",
            shown(&output)
        );
    }
}

#[test]
fn an_exclude_with_ruby_code_that_rasp_cannot_run_leaves_no_file_out_silently() {
    let start = "AllCops:\n  NewCops: disable\n  Exclude:\n    - api/old.rb\n";
    for exclude in [
        "    - <%= File.expand_path('vendor', __dir__) %>/**/*\n",
        "    - '<%= Bundler.bundle_path %>/**/*'\n",
        "<% if vendored? %>    - none.rb\n<% else %>    - '**/*'\n<% end %>",
        "<% if vendored? %><% else %>    - '**/*'<% end %>\n",
        "    - <% if vendored? %>vendor<% end %>/**/*\n",
        "<% unless vendored? %>\n    - '**/*'\n<% end %>\n",
        "<% if vendored? %>\n    - vendor/**/*\n<% end %>\n",
        "<% %w[a b].each do |dir| %>\n    - <%= dir %>/**/*\n<% end %>\n",
        "<%= vendored %><%= generated %>\n",
        "<% if %>\n    - '**/*'\n",
        "<%= vendored %> # note\n",
        "    # generated, see https://example.com\n    - <%= vendored %>/**/*\n",
        "<% if vendored? %>\n    # generated: yes\n    - gen/**/*\n<% end %>\n",
        "<% unless vendored? %>\n    - '**/*'\n<% end %>\nMetrics/BlockLength:\n  Exclude:\n    - '**/*'\n",
        "<% ENV['VDIR'] ||= 'gen' %>\n    - <%= ENV['VDIR'] %>/**/*\n",
        "<% dir = ''; other = dir << File.dirname('a/b') %>\n    - '<%= dir %>/**/*'\n",
        "<% dir = ''; dir = 'gen' if vendored? %>\n    - '<%= dir %>/**/*'\n",
        "<% dir = ''; %w[a].each { |d| dir = d } %>\n    - '<%= dir %>/**/*'\n",
        "<% dir = ''; dir << File.dirname('a/b') %>\n    - '<%= dir %>/**/*'\n",
    ] {
        let config = format!("{start}{exclude}");
        let project = Project::new(&[(".rubocop.yml", &config), ("a.rb", UGLY)]);
        for args in [&["lint", "."][..], &["fmt", "--check", "."], &["fmt", "."]] {
            let output = project.rasp(args);
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{exclude} {args:?} {text}");
            assert!(text.contains("did not follow"), "{exclude} {args:?} {text}");
            assert_eq!(project.read("a.rb"), UGLY, "{exclude} {args:?}");
        }
        for config in [config.clone(), config.replace('\n', "\r\n")] {
            let project = below(&config);
            let output = project.rasp(&["fmt", "api"]);
            let text = shown(&output);
            assert_eq!(output.status.code(), Some(2), "{config} {text}");
            assert!(text.contains("did not follow"), "{config} {text}");
            assert_eq!(project.read("api/a.rb"), UGLY, "{config} {text}");
            assert_eq!(project.read("api/old.rb"), UGLY, "{config} {text}");
        }
    }
}

#[test]
fn ruby_code_that_rasp_cannot_run_changes_no_plain_exclude() {
    let start = "AllCops:\n  NewCops: disable\n  Exclude:\n    - api/old.rb\n";
    for rest in [
        "<% unless a? %>\nLayout/LineLength:\n  Enabled: false\n<% end %>\n",
        "<% unless a? %>\n    - 'tmp/**/*'\n<% end %>\n",
        "<% unless a? %>\n<% unless b? %>\n  TargetRubyVersion: \"3.3\"\n<% end %>\n<% end %>\n",
        "<%= a %><%= b %>\n",
        "Layout/LineLength:\n  Max: <%= a %>\n",
        "Layout/LineLength: <%= a %>\n  Max: 100\n",
        "    - tmp/**/* # <%= a %>\n",
        "# <%= a %>\n",
        "inherit_mode:\n  merge:\n    - Exclude\ninherit_from: base.yml\n<% unless a? %>\nLayout/LineLength:\n<% else %>\nMetrics/LineLength:\n<% end %>\n  Max: 120\n",
        "inherit_mode:\n  merge:\n    - Exclude\ninherit_from: [\n  base.yml,\n  none.yml\n]\n<% unless a? %>\nLayout/LineLength:\n<% else %>\nMetrics/LineLength:\n<% end %>\n  Max: 120\n",
        "inherit_mode:\n  merge:\n    - Exclude\ninherit_from: base.yml\nMetrics/MethodLength:\n  AllowedPatterns: [\n    a,\n    <%= a %>]\n",
        "plugins: [\nrubocop-rails\n]\nMetrics/MethodLength:\n  AllowedMethods: [\n   <%= a %>]\n",
        "Metrics/BlockLength:\n  Max: &max <%= a %>\nMetrics/MethodLength:\n  Max: *max\nStyle/Alias:\n  Exclude: &skip\n    - gen/a.rb\nLayout/ExtraSpacing:\n  Exclude: *skip\nLayout/SpaceAroundOperators:\n  Exclude: *skip\n",
        "inherit_mode:\n  merge:\n    - Exclude\ninherit_from: [base.yml, none.yml]\n<% unless a? %>\nLayout/LineLength:\n<% else %>\nMetrics/LineLength:\n<% end %>\n  Max: 120\n",
        "inherit_mode:\n  merge:\n    - Exclude\ninherit_from:\n  - base.yml\n<% unless a? %>\n  - extra.yml\n<% end %>\n",
        "inherit_mode:\n  merge:\n    - Exclude\ninherit_from:\n  - base.yml\n<% unless a? %>\n  - extra.yml\n<% end %>\n<% unless a? %>\nLayout/LineLength:\n<% else %>\nMetrics/LineLength:\n<% end %>\n  Max: 120\n",
    ] {
        let config = if rest.starts_with("plugins:") {
            format!("{rest}{start}")
        } else {
            format!("{start}{rest}")
        };
        for config in [config.clone(), config.replace('\n', "\r\n")] {
            let project = Project::new(&[
                ("rasp.toml", "[ruby]\nallow_unfollowed_settings = true\n"),
                (".rubocop.yml", &config),
                ("base.yml", "AllCops:\n  Exclude:\n    - gen/**/*\n"),
                ("none.yml", "AllCops:\n  NewCops: disable\n"),
                ("extra.yml", "AllCops:\n  Exclude:\n    - lib/**/*\n"),
                ("gen/a.rb", UGLY),
                ("lib/a.rb", UGLY),
                ("api/a.rb", UGLY),
                ("api/old.rb", UGLY),
            ]);
            let output = shown(&project.rasp(&["fmt", "api", "gen", "lib"]));
            assert_eq!(project.read("api/a.rb"), TIDY, "{config} {output}");
            assert_eq!(project.read("api/old.rb"), UGLY, "{config} {output}");
            assert_eq!(project.read("lib/a.rb"), TIDY, "{config} {output}");
            if config.contains("base.yml") || config.contains("*skip") {
                assert_eq!(project.read("gen/a.rb"), UGLY, "{config} {output}");
            }
        }
    }
}

#[test]
fn ruby_code_that_only_reads_makes_nothing_unknown() {
    for config in [
        "<% v = \"3.3.1\"; mm = v[0, 3]; warn(!v) %>\nAllCops:\n  NewCops: disable\n  TargetRubyVersion: <%= v %>\n",
        "<% ENV['RAILS_ENV'] ||= 'test' %>\nLayout/LineLength:\n  Max: <%= ENV['NO_SUCH'] ? 100 : 120 %>\n",
        "<% ci = ENV['CI'].to_s.downcase == 'true' %>\nAllCops:\n  NewCops: <%= ENV['NO_SUCH'] || 'disable' %>\n",
    ] {
        let project = below(config);
        let output = project.rasp(&["fmt", "."]);
        assert_only_erb_was_left(&output);
        assert_eq!(project.read("api/a.rb"), TIDY, "{config}");
    }
}

fn below(config: &str) -> Project {
    Project::new(&[
        (".rubocop.yml", config),
        ("api/.standard.yml", "parallel: false\n"),
        ("api/a.rb", UGLY),
        ("api/old.rb", UGLY),
    ])
}

#[test]
fn an_include_with_ruby_code_that_rasp_cannot_run_leaves_no_file_out_silently() {
    let config = "AllCops:\n  NewCops: disable\n  Include:\n    - <%= Bundler.root %>/sub/*.rb\n";
    let project = Project::new(&[(".rubocop.yml", config), ("a.rb", UGLY)]);
    let output = project.rasp(&["lint", "."]);
    let text = shown(&output);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(text.contains("did not follow"), "{text}");
}

#[test]
fn every_rubocop_configuration_above_a_standard_one_keeps_its_excludes() {
    for gemfile in ["NOTES", "Gemfile", "app/Gemfile", "app/api/Gemfile"] {
        for dir in [".", "app", "app/api"] {
            let project = Project::new(&[
                (".rubocop.yml", "AllCops:\n  NewCops: disable\n"),
                (gemfile, ""),
                (
                    "app/.rubocop.yml",
                    "AllCops:\n  Exclude:\n    - api/old/**/*\n",
                ),
                ("app/api/.standard.yml", "parallel: false\n"),
                ("app/api/a.rb", UGLY),
                ("app/api/old/a.rb", UGLY),
            ]);
            let mut command = project.command(&["fmt", "."]);
            let output = command.current_dir(project.root.join(dir)).output();
            let output = shown(&output.unwrap());
            assert_eq!(
                project.read("app/api/a.rb"),
                TIDY,
                "{gemfile} {dir} {output}"
            );
            assert_eq!(
                project.read("app/api/old/a.rb"),
                UGLY,
                "{gemfile} {dir} {output}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn an_installed_rubocop_answers_for_an_exclude_with_ruby_code() {
    let Some(official) = official() else {
        return;
    };
    let project = Project::new(&[
        (
            ".rubocop.yml",
            "AllCops:\n  NewCops: disable\n  Exclude:\n    - <%= File.expand_path('vendor', __dir__) %>/**/*\n",
        ),
        ("a.rb", UGLY),
        ("vendor/b.rb", UGLY),
    ]);
    let output = project
        .with_rubocop_on_path(&["lint", "."], &official)
        .output()
        .unwrap();
    let text = shown(&output);
    assert!(text.contains("Layout/ExtraSpacing"), "{text}");
    assert!(!text.contains("b.rb"), "{text}");
}

#[test]
fn a_pattern_above_that_rasp_cannot_compile_is_named_and_nothing_is_rewritten() {
    for pattern in ["/\\u{6f 6c}d/", "/[/"] {
        let config = format!("AllCops:\n  Exclude:\n    - !ruby/regexp {pattern}\n");
        let project = below(&config);
        let output = project.rasp(&["fmt", "api"]);
        let text = shown(&output);
        assert_eq!(output.status.code(), Some(2), "{pattern} {text}");
        assert!(text.contains("AllCops/Exclude"), "{pattern} {text}");
        assert_eq!(project.read("api/a.rb"), UGLY, "{pattern} {text}");
        assert_eq!(project.read("api/old.rb"), UGLY, "{pattern} {text}");
    }
}

#[test]
fn configurations_above_that_inherit_from_each_other_end() {
    let config = "inherit_from: .rubocop*.yml\nAllCops:\n  Exclude:\n    - api/old.rb\n";
    let names: Vec<_> = (0..12)
        .map(|index| format!(".rubocop_{index}.yml"))
        .collect();
    let mut files = vec![
        (".rubocop.yml", config),
        ("api/.standard.yml", "parallel: false\n"),
        ("api/a.rb", UGLY),
        ("api/old.rb", UGLY),
    ];
    files.extend(names.iter().map(|name| (name.as_str(), config)));
    let project = Project::new(&files);
    let output = shown(&project.rasp(&["fmt", "api"]));
    assert_eq!(project.read("api/a.rb"), TIDY, "{output}");
    assert_eq!(project.read("api/old.rb"), UGLY, "{output}");
}

#[test]
fn a_file_that_two_configurations_above_inherit_counts_for_both() {
    let project = Project::new(&[
        (".rubocop.yml", "inherit_from: [b.yml, c.yml]\n"),
        (
            "b.yml",
            "inherit_from: common.yml\nAllCops:\n  Exclude:\n    - api/other.rb\n",
        ),
        ("c.yml", "inherit_from: common.yml\n"),
        ("common.yml", "AllCops:\n  Exclude:\n    - api/old.rb\n"),
        ("api/.standard.yml", "parallel: false\n"),
        ("api/old.rb", UGLY),
        ("api/other.rb", UGLY),
    ]);
    let output = shown(&project.rasp(&["fmt", "api"]));
    assert_eq!(project.read("api/old.rb"), UGLY, "{output}");
    assert_eq!(project.read("api/other.rb"), TIDY, "{output}");
}

#[test]
fn broken_configurations_above_that_inherit_twice_end() {
    let texts: Vec<_> = (0..30)
        .map(|index| {
            let next = index + 1;
            let name = format!("n{index}.yml");
            let text = format!(
                "inherit_from: [good.yml, n{next}.yml, ./n{next}.yml]\nStyle: 1\nAllCops:\n  Exclude:\n    - none/**/*\n"
            );
            (name, text)
        })
        .collect();
    let mut files = vec![
        (
            ".rubocop.yml",
            "inherit_from: n0.yml\nAllCops:\n  Exclude:\n    - api/old.rb\n",
        ),
        ("good.yml", "Style:\n  Enabled: true\n"),
        ("api/.standard.yml", "parallel: false\n"),
        ("api/a.rb", UGLY),
        ("api/old.rb", UGLY),
    ];
    files.extend(
        texts
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str())),
    );
    let project = Project::new(&files);
    let output = shown(&project.rasp(&["fmt", "api"]));
    assert_eq!(project.read("api/a.rb"), TIDY, "{output}");
    assert_eq!(project.read("api/old.rb"), UGLY, "{output}");
}

#[test]
fn a_repository_below_a_folder_named_modules_is_no_submodule() {
    for (link, head) in [
        ("./.bare", ".bare/HEAD"),
        ("../../modules/gone/worktrees/proj", "NOTES"),
    ] {
        let project = Project::new(&[
            (".rubocop.yml", "AllCops:\n  Exclude:\n    - modules/**/*\n"),
            ("modules/proj/.git", &format!("gitdir: {link}\n")),
            (&format!("modules/proj/{head}"), "ref: refs/heads/main\n"),
            ("modules/proj/.standard.yml", "parallel: false\n"),
            ("modules/proj/a.rb", UGLY),
        ]);
        let output = shown(&project.rasp(&["fmt", "modules/proj"]));
        assert_eq!(project.read("modules/proj/a.rb"), TIDY, "{link} {output}");
    }
}

#[test]
fn a_gap_in_a_configuration_above_names_its_file() {
    let config = "Layout/LineLength:\n  Max: <%= x %>\n";
    let project = Project::new(&[
        (".rubocop.yml", config),
        ("app/.rubocop.yml", config),
        ("app/api/.standard.yml", "parallel: false\n"),
        ("app/api/a.rb", UGLY),
    ]);
    let text = shown(&project.rasp(&["lint", "."]));
    assert!(text.contains("x in .rubocop.yml"), "{text}");
    assert!(text.contains("x in app/.rubocop.yml"), "{text}");
}

#[test]
fn a_config_inherited_under_an_unknown_condition_leaves_no_file_out_silently() {
    for config in [
        "<% unless vendored? %>\ninherit_from: base.yml\n<% end %>\nAllCops:\n  NewCops: disable\n",
        "inherit_from:\n  - none.yml\n<% unless vendored? %>\n  - base.yml\n<% end %>\n",
    ] {
        for standard in ["NOTES", "api/.standard.yml"] {
            let project = Project::new(&[
                (".rubocop.yml", config),
                ("base.yml", "AllCops:\n  Exclude:\n    - api/**/*\n"),
                ("none.yml", "AllCops:\n  NewCops: disable\n"),
                (standard, ""),
                ("api/a.rb", UGLY),
            ]);
            for args in [&["lint", "."][..], &["fmt", "--check", "api"]] {
                let output = project.rasp(args);
                let text = shown(&output);
                assert_eq!(output.status.code(), Some(2), "{config} {args:?} {text}");
                assert!(text.contains("did not follow"), "{config} {args:?} {text}");
            }
        }
    }
}

#[test]
fn a_standard_submodule_keeps_the_excludes_of_its_outer_repository() {
    for (link, is_submodule) in [
        (".git/modules/api", true),
        (".git/modules/worktrees/api", true),
        ("main/.git/worktrees/fix/modules/api", true),
        (".bare/worktrees/fix/modules/api", true),
        ("store/modules/api", true),
        ("gone/.git/modules/api", true),
        ("gone/modules/.git/worktrees/api", false),
        ("modules/main/.git/worktrees/api", false),
        (".git/modules/api/worktrees/fix", false),
    ] {
        let git = if is_submodule { "HEAD" } else { "commondir" };
        let git = if link.starts_with("gone") {
            "NOTES".to_owned()
        } else {
            format!("{link}/{git}")
        };
        let project = Project::new(&[
            (".rubocop.yml", "AllCops:\n  Exclude:\n    - api/old.rb\n"),
            (&git, "../..\n"),
            ("api/.git", &format!("gitdir: ../{link}\n")),
            ("api/.standard.yml", "parallel: false\n"),
            ("api/a.rb", UGLY),
            ("api/old.rb", UGLY),
        ]);
        let output = shown(&project.rasp(&["fmt", "."]));
        let old = if is_submodule { UGLY } else { TIDY };
        assert_eq!(project.read("api/a.rb"), TIDY, "{link} {output}");
        assert_eq!(project.read("api/old.rb"), old, "{link} {output}");
    }
}

#[cfg(unix)]
#[test]
fn a_named_link_that_the_config_excludes_is_left_out() {
    let project = Project::new(&[
        (".rubocop.yml", "AllCops:\n  Exclude: [link.rb]\n"),
        ("lib/real.rb", UGLY),
    ]);
    std::os::unix::fs::symlink("lib/real.rb", project.root.join("link.rb")).unwrap();
    let left_out = shown(&project.rasp(&["lint", "link.rb"]));
    assert!(!left_out.contains("Layout/ExtraSpacing"), "{left_out}");
    let linted = shown(&project.rasp(&["lint", "lib/real.rb"]));
    assert!(linted.contains("Layout/ExtraSpacing"), "{linted}");
}

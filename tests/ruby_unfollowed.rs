use std::path::PathBuf;
use std::process::{Command, Output};

const PLAIN: &str = "AllCops:\n  NewCops: disable\n";
const DOUBLE: &str =
    "AllCops:\n  NewCops: disable\nStyle/StringLiterals:\n  EnforcedStyle: double_quotes\n";
const SINGLE_QUOTED: &str = "# frozen_string_literal: true\n\nputs 'hi'\n";
#[cfg(unix)]
const DOUBLE_QUOTED: &str = "# frozen_string_literal: true\n\nputs \"hi\"\n";
const UGLY: &str = "# frozen_string_literal: true\n\nx  =  'hi'\nputs x\n";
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
            .env("PATH", "")
            .env("HOME", &self.root)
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
    let Some(official) = std::env::var_os("RASP_PARITY_RUBOCOP") else {
        assert!(
            std::env::var_os("CI").is_none(),
            "RASP_PARITY_RUBOCOP must point at the official RuboCop in CI"
        );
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

#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const GITLAB: &str = "\
default:
  before_script:
    - echo \u{e9} && cd $DIR
.base:
  script: &steps
    - test -n $NAME
    - |
      for f in $FILES; do
        rm $f
      done
build:
  extends: .base
  script: *steps
windows:
  tags: [windows]
  script:
    - Remove-Item $x
";

const CIRCLECI: &str = "\
jobs:
  build:
    steps:
      - run: echo $NAME
      - run:
          command: |
            cat $FILE << parameters.flags >> \\<<EOF
            text
            EOF
      - run:
          shell: python3
          command: print($x)
";

fn lint(dir: &Path, args: &[&str]) -> (Vec<String>, String, Option<i32>) {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "concise"])
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("SHELLCHECK_OPTS")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&output.stdout).into_owned();
    let found = out
        .lines()
        .filter(|line| line.contains("shellcheck/SC"))
        .map(|line| {
            let place: Vec<&str> = line.splitn(4, ':').take(3).collect();
            let code = line.split("shellcheck/").nth(1).unwrap_or_default();
            let code: String = code.chars().take_while(|c| c.is_alphanumeric()).collect();
            format!("{} {code}", place.join(":").replace('\\', "/"))
        })
        .collect();
    let error = String::from_utf8_lossy(&output.stderr).into_owned();
    (found, format!("{out}{error}"), output.status.code())
}

fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

#[test]
fn gitlab_scripts_are_checked_where_they_stand() {
    let want = [
        ".gitlab-ci.yml:3:20 SC2086",
        ".gitlab-ci.yml:6:15 SC2086",
        ".gitlab-ci.yml:9:12 SC2086",
    ];
    for text in [
        GITLAB.to_owned(),
        GITLAB.replace('\n', "\r\n"),
        format!("\u{feff}{GITLAB}"),
        GITLAB.trim_end().to_owned(),
    ] {
        let dir = repo(&[(".gitlab-ci.yml", &text)]);
        let (found, output, code) = lint(dir.path(), &["."]);
        assert_eq!(found, want, "{output}");
        assert_eq!(code, Some(0), "{output}");
    }
}

#[test]
fn circleci_scripts_are_checked_where_they_stand() {
    let dir = repo(&[("a b/.circleci/config.yml", CIRCLECI)]);
    let (found, output, _) = lint(dir.path(), &["."]);
    assert_eq!(
        found,
        [
            "a b/.circleci/config.yml:4:19 SC2086",
            "a b/.circleci/config.yml:7:17 SC2086",
        ],
        "{output}"
    );
}

#[test]
fn makefiles_packages_pages_and_composite_actions_are_checked_where_they_stand() {
    let makefile = "all: a\n\t@echo $$HOME $@ $(X)\n\t$(Q)for i in $$LIST; do \\\n\t  rm \"$$i\" $$i; \\\n\tdone\n";
    let action = "runs:\n  using: composite\n  steps:\n    - run: cd $DIR && ls \"${{ inputs.a }}\"\n      shell: bash\n";
    let package = "{\n  \"scripts\": {\n    \"build\": \"rm -r \\\"$OUT\\\" $OUT\"\n  }\n}\n";
    let page = "# Ä\n\n- b\n\n  ```sh\n  #!/bin/sh\n  ls $1\n  ```\n\n```sh\n$ ls $1\n```\n\n1. ```sh\n   #!/bin/bash\n   ls $1\n   ```\n";
    for ending in ["\n", "\r\n"] {
        let dir = repo(&[
            ("a b/Makefile", &makefile.replace('\n', ending)),
            ("action.yml", &action.replace('\n', ending)),
            ("docs/a.md", &page.replace('\n', ending)),
            ("web/package.json", &package.replace('\n', ending)),
        ]);
        let (found, output, _) = lint(dir.path(), &["."]);
        assert_eq!(
            found,
            [
                "a b/Makefile:2:8 SC2086",
                "a b/Makefile:4:13 SC2086",
                "action.yml:4:15 SC2086",
                "docs/a.md:7:6 SC2086",
                "docs/a.md:16:7 SC2086",
                "web/package.json:3:30 SC2086",
            ],
            "{output}"
        );
    }
}

#[test]
fn settings_and_directives_apply_and_fixes_leave_the_file_alone() {
    let text = "a:\n  script:\n    - |\n      # shellcheck disable=SC2086\n      echo $x\n      echo $y\n  after_script:\n    - echo `b` $y\n";
    let dir = repo(&[
        (".gitlab-ci.yml", text),
        (".shellcheckrc", "disable=SC2046\n"),
    ]);
    let (found, output, _) = lint(dir.path(), &["--fix", "."]);
    assert_eq!(
        found,
        [".gitlab-ci.yml:8:12 SC2006", ".gitlab-ci.yml:8:16 SC2086"],
        "{output}"
    );
    let after = std::fs::read_to_string(dir.path().join(".gitlab-ci.yml")).unwrap();
    assert_eq!(after, text);
}

#[test]
fn a_file_that_is_no_yaml_is_named_and_does_not_stop_the_run() {
    let deep = format!("script: {}", "[".repeat(100_000));
    let hidden = deep.replace(": ", ":\t");
    for text in ["script: [b\n", &deep, &hidden] {
        let dir = repo(&[(".gitlab-ci.yml", text), ("Makefile", "a:\n\techo $$x\n")]);
        for (target, want) in [(".", &["Makefile:2:7 SC2086"][..]), (".gitlab-ci.yml", &[])] {
            let (found, output, code) = lint(dir.path(), &[target]);
            assert_eq!(found, want, "{output}");
            assert!(output.contains("1 file skipped"), "{output}");
            let is_invalid = text.ends_with("[b\n");
            assert_eq!(code, Some(i32::from(is_invalid)), "{output}");
        }
    }
    for text in ["", "# nothing\n", "a: 1\n", "- b\n"] {
        let dir = repo(&[(".gitlab-ci.yml", text)]);
        let (_, output, code) = lint(dir.path(), &["."]);
        assert_eq!(code, Some(0), "{text:?} {output}");
    }
}

#[test]
fn hidden_levels_do_not_stop_the_formatter_or_the_linter() {
    for text in [
        format!("script:\t{}", "[".repeat(200_000)),
        format!("\u{feff}{}script\n", "- ".repeat(200_000)),
        format!("[script{}", ": ".repeat(200_000)),
    ] {
        let dir = repo(&[(".gitlab-ci.yml", &text), ("a.json", "{\"a\":1}\n")]);
        let (_, output, code) = lint(dir.path(), &["."]);
        assert!(output.contains("1 file skipped"), "{output}");
        assert_eq!(code, Some(0), "{output}");
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "."])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let output = String::from_utf8_lossy(&output.stdout);
        assert!(output.contains("nested too deep"), "{output}");
        let after = std::fs::read_to_string(dir.path().join(".gitlab-ci.yml")).unwrap();
        assert_eq!(after, text);
        let other = std::fs::read_to_string(dir.path().join("a.json")).unwrap();
        assert_eq!(other, "{ \"a\": 1 }\n");
    }
}

#[test]
fn a_page_keeps_its_link_check() {
    let page =
        "# A\n\n[x](missing.md)\n\n```c\n#include <stdio.h>\n```\n\n```sh\n#!/bin/sh\nls $1\n```\n";
    let dir = repo(&[("README.md", page)]);
    for target in [".", "README.md"] {
        let (found, output, code) = lint(dir.path(), &[target]);
        assert_eq!(found, ["README.md:11:4 SC2086"], "{output}");
        assert!(output.contains("links/missing-file"), "{output}");
        assert_eq!(code, Some(1), "{output}");
    }
}

#[test]
fn lines_that_look_like_c_do_not_hide_a_file() {
    let dir = repo(&[
        (".gitlab-ci.yml", "#ifdef X\na:\n  script: ls $x\n"),
        ("Makefile", "all:\n\tls $$x\n#define FOO 1\n"),
    ]);
    let (found, output, _) = lint(dir.path(), &["."]);
    assert_eq!(
        found,
        [".gitlab-ci.yml:3:14 SC2086", "Makefile:2:5 SC2086"],
        "{output}"
    );
}

#[test]
fn a_kind_of_file_a_folder_or_a_rule_can_be_turned_off() {
    let files = [
        ("fix/.gitlab-ci.yml", "script: [b\n"),
        ("fix/Makefile", "a:\n\tls $$x\n"),
        ("Makefile", "a:\n\tls $$x `b`\n"),
        ("a.sh", "#!/bin/sh\nls $1\n"),
    ];
    let off = |files: &str| {
        format!("[[overrides]]\nfiles = [\"{files}\"]\nrules = {{ shellcheck = \"off\" }}\n")
    };
    let one = "[rules]\n\"shellcheck/SC2086\" = \"off\"\n\"shellcheck/SC2006\" = \"error\"\n";
    let all = [
        "Makefile:2:5 SC2086",
        "Makefile:2:9 SC2006",
        "Makefile:2:9 SC2046",
        "fix/Makefile:2:5 SC2086",
    ];
    for (config, want, is_named, code) in [
        (String::new(), &all[..], true, 0),
        (off("fix/**"), &all[..3], false, 0),
        (off("**/Makefile"), &[], true, 0),
        (off("**"), &[], false, 0),
        (one.to_owned(), &all[1..3], true, 1),
    ] {
        let without_yaml = format!(
            "[rules]\nyaml = \"off\"\n{}",
            config.trim_start_matches("[rules]\n")
        );
        let mut files = files.to_vec();
        files.push(("rasp.toml", &without_yaml));
        let dir = repo(&files);
        let (found, output, exit) = lint(dir.path(), &["."]);
        let found: Vec<&String> = found.iter().filter(|line| line.contains("Make")).collect();
        assert_eq!(found, want, "{config}{output}");
        let named = output.contains("not valid YAML");
        assert_eq!(named, is_named, "{config}{output}");
        assert_eq!(exit, Some(code), "{config}{output}");
    }
}

#[test]
fn packages_and_actions_that_nothing_can_run_are_passed_over() {
    let dir = repo(&[
        ("package.json", "{ \"scripts\": {"),
        ("a/action.yml", "{{ range }}\na: [\n"),
    ]);
    for target in [".", "package.json"] {
        let (found, output, code) = lint(dir.path(), &[target]);
        assert!(
            found.is_empty() && !output.contains("incomplete"),
            "{output}"
        );
        assert_eq!(code, Some(0), "{output}");
    }
}

#[test]
fn unknown_text_and_the_way_a_step_runs_are_respected() {
    let action = "runs:\n  steps:\n    - shell: sh\n      run: ${{ inputs.a }} ( ; ls $x\n    - shell: sh\n      run: ls $x ( ; b\n    - shell: sh\n      run: |\n        x=1\n        [ \"${{ inputs.a }}\" = a ]\n";
    let circle = "jobs:\n  a:\n    steps:\n      - run: echo 'export A=$B' >> $BASH_ENV\n";
    let make = "SHELL := bash\n.SHELLFLAGS := -eu -o pipefail -c\na:\n\tcd foo; ls\n\tcd foo\n";
    let package = "{\"scripts\": {\"a\": \"echo \\ud83d\\ude80 $x\", \"b\": \"cd foo\", \"c\": \"cd foo; ls\"}}\n";
    let dir = repo(&[
        ("action.yml", action),
        (".circleci/config.yml", circle),
        ("Makefile", make),
        ("package.json", package),
    ]);
    let (found, output, _) = lint(dir.path(), &["."]);
    let of = |name: &str| -> Vec<&str> {
        let lines = found.iter().filter_map(|line| line.strip_prefix(name));
        lines.collect()
    };
    let action = of("action.yml:");
    assert!(action.iter().all(|line| line.starts_with("6:")), "{output}");
    assert!(
        action.iter().any(|line| line.ends_with("SC1088")),
        "{output}"
    );
    assert_eq!(of(".circleci/config.yml:"), ["4:36 SC2086"], "{output}");
    assert!(of("Makefile:").is_empty(), "{output}");
    assert_eq!(
        of("package.json:"),
        ["1:38 SC2086", "1:64 SC2164"],
        "{output}"
    );
}

#[test]
fn a_fix_from_inside_the_folder_leaves_the_file_alone() {
    let circle = "jobs:\n  a:\n    steps:\n      - run: echo `ls` \"$x\"\n";
    let gitlab = "a:\n  script: echo `ls` \"$x\"\n";
    for (folder, name, text, place) in [
        (".circleci", "config.yml", circle, "config.yml:4:19 "),
        (".gitlab-ci", "all.yml", gitlab, "all.yml:2:16 "),
        (".gitlab/ci", "b.yaml", gitlab, "b.yaml:2:16 "),
    ] {
        let path = format!("{folder}/{name}");
        let dir = repo(&[(&path, text)]);
        for args in [&["."][..], &[name], &["--fix", "."], &["--fix", name]] {
            let (found, output, code) = lint(&dir.path().join(folder), args);
            let want = [format!("{place}SC2006"), format!("{place}SC2046")];
            assert_eq!(found, want, "{output}");
            assert_eq!(code, Some(0), "{output}");
            let after = std::fs::read_to_string(dir.path().join(&path)).unwrap();
            assert_eq!(after, text, "{args:?}");
        }
    }
}

#[test]
fn a_comparison_with_unknown_text_is_not_judged() {
    let action = "runs:\n  steps:\n    - shell: bash\n      run: |\n        [[ \"${{ inputs.a }}\" == v* ]]\n        case \"${{ inputs.a }}-$HOME\" in linux-*) ;; esac\n";
    let circle = "jobs:\n  a:\n    steps:\n      - run: '[[ \"<< parameters.v >>\" == v* ]]'\n";
    let gitlab = "a:\n  script: '[[ \"$[[ inputs.v ]]\" == v* ]]'\n";
    let make = "SHELL = bash\na:\n\t[[ \"$(V)\" != *-dev ]]\n\tread $(O) x\n";
    let dir = repo(&[
        ("action.yml", action),
        (".circleci/config.yml", circle),
        (".gitlab-ci.yml", gitlab),
        ("Makefile", make),
    ]);
    let (found, output, code) = lint(dir.path(), &["."]);
    assert_eq!(found, [""; 0], "{output}");
    assert_eq!(code, Some(0), "{output}");
}

#[test]
fn settings_name_the_shell() {
    let page = "```sh\n#!/bin/sh\n# shellcheck shell=bash\n[[ a = \"$x\" ]]\n```\n";
    let make =
        "a:\n\t# /etc is read\n\t[[ a = \"$$x\" ]]\n\t$(AWK) '{print $$1}' a\n\tcd b; \\\n\n";
    let dir = repo(&[
        ("a/README.md", page),
        ("a/package.json", "{\"scripts\": {\"a\": \"# /etc\"}}\n"),
        ("b/Makefile", make),
        ("b/.shellcheckrc", "shell=bash\nfoo=bar\n"),
    ]);
    let (found, output, _) = lint(dir.path(), &["."]);
    assert_eq!(found, [""; 0], "{output}");
}

#[test]
fn single_quotes_after_an_unknown_name_are_not_judged() {
    let make = "a:\n\t$(AWK) -F';' '{print $$1}' a\n\tif $(AWK) '{print $$1}' a; then b; fi\n\tV=`$(AWK) '{print $$1}' a`; echo \"$$V\"\n\t$(SED) -e 's|a|b|' \\\n\t  -e 's|$$x|c|' a\n\t$(Q)echo '$$x'\n\techo a; \\\n\techo '$$x' $(Y)\n";
    let dir = repo(&[("Makefile", make)]);
    let (found, output, _) = lint(dir.path(), &["."]);
    assert_eq!(found, ["Makefile:9:7 SC2016"], "{output}");
}

#[test]
fn many_files_are_checked_in_order() {
    let names: Vec<String> = (10..60).map(|at| format!("p{at}/package.json")).collect();
    let script = format!(
        "{{\"scripts\": {{\"a\": \"echo $x{}\"}}}}\n",
        " && ls".repeat(100)
    );
    let files: Vec<(&str, &str)> = names.iter().map(|name| (&**name, &*script)).collect();
    let dir = repo(&files);
    let (found, output, _) = lint(dir.path(), &["."]);
    let want: Vec<String> = names
        .iter()
        .map(|name| format!("{name}:1:25 SC2086"))
        .collect();
    assert_eq!(found, want, "{output}");
}

#[test]
fn only_an_error_of_shellcheck_is_an_error() {
    for (line, codes, code) in [
        ("echo a > b > c", &["SC2261", "SC2261"][..], 1),
        ("echo 'a", &["SC1073", "SC1072"], 1),
        ("cat $$(which b)", &["SC2046"], 0),
        ("for a in $$(ls b); do c \"$$a\"; done", &["SC2045"], 0),
        ("[[ -n $$x ]]", &["SC3010"], 0),
        ("echo === a ===", &["SC2284"], 0),
        ("echo = a", &["SC2283"], 0),
        ("((ls) || true) && ls", &["SC1105"], 0),
        ("a || exit -1", &["SC3426"], 0),
        ("for a in \"*.c\"; do ls $$a; done", &["SC2066"], 0),
    ] {
        let dir = repo(&[("Makefile", &format!("a:\n\t{line}\n"))]);
        let (found, output, exit) = lint(dir.path(), &["."]);
        let found: Vec<&str> = found
            .iter()
            .filter_map(|line| line.split(' ').nth(1))
            .collect();
        assert!(codes.iter().all(|code| found.contains(code)), "{output}");
        assert_eq!(exit, Some(code), "{output}");
    }
}

#[test]
fn a_comment_in_a_recipe_of_several_lines_needs_its_backslash() {
    let make = "a:\n\t@if [ -d . ]; then \\\n\t  # why \\\n\t  ls $$x; \\\n\tfi\n";
    let dir = repo(&[("Makefile", make)]);
    let (found, output, code) = lint(dir.path(), &["."]);
    assert_eq!(found, ["Makefile:4:7 SC2086"], "{output}");
    assert_eq!(code, Some(0), "{output}");
}

#[test]
fn a_note_about_the_syntax_hides_no_other_finding() {
    let make = "a:\n\techo $(X); grep a\\-b $$x\nb:\n\techo $(X) ( ; ls $$x\n";
    let dir = repo(&[("Makefile", make)]);
    let (found, output, code) = lint(dir.path(), &["."]);
    let of = |code: &str| found.iter().filter(|line| line.ends_with(code)).count();
    assert_eq!(of("SC2086"), 1, "{output}");
    assert!(
        found.contains(&"Makefile:2:23 SC2086".to_owned()),
        "{output}"
    );
    assert_eq!(code, Some(0), "{output}");
}

#[test]
fn a_variable_that_is_set_to_test_is_no_finding() {
    let package = "{\"scripts\": {\"a\": \"NODE_ENV=test mocha $x\"}}\n";
    let dir = repo(&[("package.json", package)]);
    let (found, output, _) = lint(dir.path(), &["."]);
    assert_eq!(found, ["package.json:1:40 SC2086"], "{output}");
}

#[test]
fn a_batch_command_after_another_one_is_left_alone() {
    for script in [
        "tsc && if not exist dist\\\\x mkdir dist\\\\x",
        "npm run a && if exist dist (rmdir dist)",
        "(if exist build rd /s /q build)",
        "@if exist a del a",
        "cd x && for /d %i in (*) do rd /s /q %i",
        "npm run x || exit /b 0",
    ] {
        let package = format!("{{\"scripts\": {{\"a\": \"{script}\"}}}}\n");
        let dir = repo(&[("package.json", &package)]);
        let (found, output, code) = lint(dir.path(), &["."]);
        assert_eq!(found, [""; 0], "{script}: {output}");
        assert_eq!(code, Some(0), "{script}: {output}");
    }
    for job in [
        "  tags: [win10]\n  script: ls $x\n",
        "  tags: [vs2019]\n  script:\n    - msbuild a.sln\n    - if not exist out mkdir out\n",
    ] {
        let dir = repo(&[(".gitlab-ci.yml", &format!("a:\n{job}"))]);
        let (found, output, code) = lint(dir.path(), &["."]);
        assert_eq!(found, [""; 0], "{job}: {output}");
        assert_eq!(code, Some(0), "{job}: {output}");
    }
    let sound = "a:\n  script: if [ -d exist ]; then ls $x; fi\n";
    let dir = repo(&[(".gitlab-ci.yml", sound)]);
    let (found, output, _) = lint(dir.path(), &["."]);
    assert_eq!(found, [".gitlab-ci.yml:2:36 SC2086"], "{output}");
}

#[test]
fn a_makefile_that_reads_others_may_have_another_shell() {
    let line = "a:\n\t[[ -n $$x ]] && echo $$x\n";
    let dir = repo(&[
        ("a/Makefile", &format!("include b.mk\n{line}")),
        ("b/c.mk", line),
        ("d/Makefile", line),
    ]);
    let (found, output, code) = lint(dir.path(), &["."]);
    assert_eq!(
        found,
        [
            "a/Makefile:3:23 SC2086",
            "b/c.mk:2:23 SC2086",
            "d/Makefile:2:2 SC3010",
            "d/Makefile:2:23 SC2086",
        ],
        "{output}"
    );
    assert_eq!(code, Some(0), "{output}");
}

#[test]
fn packages_run_in_the_shell_that_npm_or_pnpm_is_told_to_use() {
    let package = "{\"scripts\": {\"a\": \"[[ -n $x ]] && ls $x\"}}\n";
    let both = ["b/package.json:1:20 SC3010", "b/package.json:1:38 SC2086"];
    for (name, setting, want) in [
        (".npmrc", "a=b\n", &both[..]),
        (".npmrc", "script-shell = \"/bin/bash\"\n", &both[1..]),
        ("pnpm-workspace.yaml", "scriptShell: bash\n", &both[1..]),
        (".npmrc", "script-shell=C:\\Windows\\cmd.exe\n", &[]),
    ] {
        let dir = repo(&[("b/package.json", package), (name, setting)]);
        let (found, output, _) = lint(dir.path(), &["."]);
        assert_eq!(found, want, "{setting}{output}");
    }
}

#[test]
fn scripts_for_windows_and_notes_are_left_alone() {
    let gitlab =
        "a:\n  script:\n    - |\n      if (Test-Path $DIR) { $(Get-Item $DIR).Refresh() }\n";
    let circle = "jobs:\n  a:\n    machine: {image: windows-server-2022}\n    steps:\n      - run: ls $x\n  b:\n    shell: powershell.exe\n    steps:\n      - run: ls $x\n";
    let make = "a:\n\tcopy /Y $$x\nifeq ($(OS),Windows_NT)\n\tls $$x\nendif\n";
    let package = "{\"scripts\": {\"//\": \"it's $x\", \"a:windows\": \"ls $x\", \"b\": \"set A=%B% && ls $x\"}}\n";
    let dir = repo(&[
        (".gitlab-ci.yml", gitlab),
        (".circleci/config.yml", circle),
        ("Makefile", make),
        ("package.json", package),
    ]);
    let (found, output, code) = lint(dir.path(), &["."]);
    assert_eq!(found, [""; 0], "{output}");
    assert_eq!(code, Some(0), "{output}");
}

#[cfg(unix)]
mod starts {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;
    use std::process::{Command, Output};

    use super::repo;

    fn fake(tools: &Path) {
        let log = tools.join("runs");
        let text = format!(
            "#!/bin/sh\necho run >> '{}'\necho '{{\"comments\":[]}}'\n",
            log.display()
        );
        let path = tools.join("shellcheck");
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn lint(dir: &Path, tools: &Path) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "."])
            .current_dir(dir)
            .env("RASP_SHELLCHECK", tools.join("shellcheck"))
            .env("RASP_CACHE_DIR", tools.join("cache"))
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap()
    }

    fn runs(tools: &Path) -> usize {
        std::fs::read_to_string(tools.join("runs")).map_or(0, |text| text.lines().count())
    }

    #[test]
    fn all_pieces_of_a_project_share_one_start() {
        let rule = |at| format!("a{at}:\n\techo $$x{at}\n");
        let make: String = (0..15).map(rule).collect();
        let package = "{\"scripts\": {\"a\": \"ls $x\"}}\n";
        let dir = repo(&[
            ("Makefile", &make),
            ("a/package.json", package),
            ("b/package.json", package),
            (".gitlab-ci.yml", "a:\n  script: ls $x\n"),
        ]);
        let tools = tempfile::tempdir().unwrap();
        fake(tools.path());
        for _ in 0..2 {
            assert!(lint(dir.path(), tools.path()).status.success());
            assert_eq!(runs(tools.path()), 1);
        }
        let changed = package.replace("ls", "cat");
        std::fs::write(dir.path().join("a/package.json"), changed).unwrap();
        assert!(lint(dir.path(), tools.path()).status.success());
        assert_eq!(runs(tools.path()), 2);
    }

    #[test]
    fn simple_commands_need_no_shellcheck() {
        let package = "{\"scripts\": {\"a\": \"tsc && jest --ci\"}}\n";
        let dir = repo(&[
            ("package.json", package),
            ("README.md", "```sh\nls $x\n```\n"),
            ("Makefile", "a:\n\tgo build ./...\n"),
            ("rasp.toml", "[rules]\nlinks = \"off\"\n"),
        ]);
        let tools = tempfile::tempdir().unwrap();
        fake(tools.path());
        assert!(lint(dir.path(), tools.path()).status.success());
        assert_eq!(runs(tools.path()), 0);
    }

    #[test]
    fn a_missing_shellcheck_is_named_and_stops_nothing() {
        let dir = repo(&[("Makefile", "a:\n\tls $$x\n")]);
        let tools = tempfile::tempdir().unwrap();
        let output = lint(dir.path(), tools.path());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains("shellcheck"), "{output:?}");
        assert_eq!(output.status.code(), Some(0), "{output:?}");
    }

    #[test]
    fn a_machine_without_a_network_gets_a_warning_and_no_failure() {
        let dir = repo(&[
            ("Makefile", "a:\n\tls $$x\n"),
            ("package.json", "{\"scripts\": {\"a\": \"ls $x\"}}\n"),
        ]);
        let tools = tempfile::tempdir().unwrap();
        for args in [&["lint"][..], &["lint", "Makefile"], &["lint", "--fix"]] {
            let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
                .args(args)
                .current_dir(dir.path())
                .env("PATH", "")
                .env("RASP_OFFLINE", "1")
                .env("RASP_TOOLS_DIR", tools.path().join("tools"))
                .env("RASP_CACHE_DIR", tools.path().join("cache"))
                .env_remove("RASP_SHELLCHECK")
                .env_remove("RASP_STRICT")
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            let error = String::from_utf8_lossy(&output.stderr);
            assert!(error.contains("shellcheck"), "{args:?} {output:?}");
            assert_eq!(output.status.code(), Some(0), "{args:?} {output:?}");
        }
    }

    #[test]
    fn a_pipeline_passes_without_shellcheck_and_asks_again_once_it_is_there() {
        let dir = repo(&[
            ("Makefile", "a:\n\tls $$x\n"),
            ("rasp.toml", "[tasks.scripts]\nstep = \"lint\"\n"),
        ]);
        let tools = tempfile::tempdir().unwrap();
        fake(tools.path());
        let run = |args: &[&str], shellcheck: Option<&Path>| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
            _ = command
                .args(args)
                .current_dir(dir.path())
                .env("RASP_OFFLINE", "1")
                .env("RASP_TOOLS_DIR", tools.path().join("tools"))
                .env("RASP_CACHE_DIR", tools.path().join("cache"))
                .env_remove("RASP_SHELLCHECK")
                .env_remove("RASP_STRICT")
                .env_remove("GITHUB_ACTIONS");
            if let Some(shellcheck) = shellcheck {
                _ = command.env("RASP_SHELLCHECK", shellcheck);
            }
            let output = command.output().unwrap();
            let text = [output.stdout, output.stderr].concat();
            let text = String::from_utf8_lossy(&text).into_owned();
            (text, output.status.code())
        };
        for args in [
            &["run", "scripts"][..],
            &["run", "lint"],
            &["run", "scripts"],
        ] {
            let (text, code) = run(args, None);
            assert_eq!(code, Some(0), "{args:?} {text}");
            assert!(text.contains("could not check every script"), "{text}");
            assert!(!text.contains("(1 cached)"), "{args:?} {text}");
        }
        let shellcheck = tools.path().join("shellcheck");
        for at in 1..3 {
            let (text, code) = run(&["run", "scripts"], Some(&shellcheck));
            assert_eq!(code, Some(0), "{text}");
            assert!(!text.contains("could not check"), "{text}");
            assert_eq!(text.contains("(1 cached)"), at == 2, "{text}");
            assert_eq!(runs(tools.path()), 1);
        }
    }

    #[test]
    fn a_pipe_in_the_place_of_the_npm_settings_holds_nothing_up() {
        let dir = repo(&[("package.json", "{\"scripts\": {\"a\": \"ls $x\"}}\n")]);
        let made = Command::new("mkfifo")
            .arg(dir.path().join(".npmrc"))
            .status()
            .unwrap();
        assert!(made.success());
        let tools = tempfile::tempdir().unwrap();
        fake(tools.path());
        let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "."])
            .current_dir(dir.path())
            .env("RASP_SHELLCHECK", tools.path().join("shellcheck"))
            .env("RASP_CACHE_DIR", tools.path().join("cache"))
            .env_remove("GITHUB_ACTIONS")
            .spawn()
            .unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if std::time::Instant::now() > end {
                child.kill().unwrap();
                _ = child.wait().unwrap();
                panic!("rasp waits for the pipe");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert!(status.success());
        assert_eq!(runs(tools.path()), 1);
    }
}

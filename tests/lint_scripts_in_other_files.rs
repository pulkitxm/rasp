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
fn a_file_that_cannot_be_read_is_not_reported_as_clean() {
    let deep = "[".repeat(100_000);
    let hidden = format!("a:\t{deep}");
    for text in ["a: [b\n", &deep, &hidden] {
        let dir = repo(&[(".gitlab-ci.yml", text), ("Makefile", "a:\n\techo $$x\n")]);
        let (found, output, _) = lint(dir.path(), &["."]);
        assert_eq!(found, ["Makefile:2:7 SC2086"], "{output}");
        assert!(output.contains("could not lint .gitlab-ci.yml"), "{output}");
        assert!(output.contains("incomplete"), "{output}");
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
        format!("a:\t{}", "[".repeat(200_000)),
        format!("\u{feff}{}b\n", "- ".repeat(200_000)),
        format!("[{}", ": ".repeat(200_000)),
    ] {
        let dir = repo(&[(".gitlab-ci.yml", &text), ("a.json", "{\"a\":1}\n")]);
        let (_, output, _) = lint(dir.path(), &["."]);
        assert!(output.contains("could not lint .gitlab-ci.yml"), "{output}");
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "."])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(errors.contains("nested too deep"), "{errors}");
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
fn a_rule_that_is_off_also_silences_a_broken_file() {
    let off = "[[overrides]]\nfiles = [\"fix/**\"]\nrules = { shellcheck = \"off\" }\n";
    let one = "[rules]\nshellcheck = \"off\"\n\"shellcheck/SC2086\" = \"warn\"\n";
    let files = [
        ("fix/.gitlab-ci.yml", "a: [b\n"),
        ("fix/Makefile", "a:\n\tls $$x\n"),
    ];
    for (config, complete) in [("", false), (one, false), (off, true)] {
        let dir = repo(&[files[0], files[1], ("rasp.toml", config)]);
        let (found, output, code) = lint(dir.path(), &["."]);
        assert_eq!(found.is_empty(), complete, "{output}");
        assert_eq!(!output.contains("incomplete"), complete, "{output}");
        assert_eq!(code, Some(0), "{output}");
        let (_, output, code) = lint(dir.path(), &["fix/.gitlab-ci.yml"]);
        assert_eq!(code, Some(if complete { 0 } else { 2 }), "{output}");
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
            assert_eq!(code, Some(1), "{output}");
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
fn only_a_broken_file_that_was_named_stops_the_run() {
    let dir = repo(&[
        ("README.md", "# A\n\n```sh\n#!/bin/sh\nls\n```\n"),
        (".gitlab-ci.yml", "a: [b\n"),
    ]);
    for (args, want) in [
        (&["README.md", "."][..], 0),
        (&["README.md", ".gitlab-ci.yml"], 2),
    ] {
        let (_, output, code) = lint(dir.path(), args);
        assert!(output.contains("could not lint .gitlab-ci.yml"), "{output}");
        assert_eq!(code, Some(want), "{output}");
    }
}

#[test]
fn settings_name_the_shell_and_their_errors_stay_in_their_file() {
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
    assert_eq!(found, ["b/.shellcheckrc:2:1 SC1107"], "{output}");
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

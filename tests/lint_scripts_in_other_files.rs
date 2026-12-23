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
    let page = "# Ä\n\n- b\n\n  ```sh\n  #!/bin/sh\n  ls $1\n  ```\n\n```sh\n$ ls $1\n```\n";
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
                "web/package.json:3:30 SC2086",
            ],
            "{output}"
        );
    }
}

#[test]
fn settings_and_directives_apply_and_fixes_leave_the_file_alone() {
    let text = "a:\n  script:\n    - |\n      # shellcheck disable=SC2086\n      echo $x\n      echo `b` $y\n";
    let dir = repo(&[
        (".gitlab-ci.yml", text),
        (".shellcheckrc", "disable=SC2046\n"),
    ]);
    let (found, output, _) = lint(dir.path(), &["--fix", "."]);
    assert_eq!(
        found,
        [".gitlab-ci.yml:6:12 SC2006", ".gitlab-ci.yml:6:16 SC2086"],
        "{output}"
    );
    let after = std::fs::read_to_string(dir.path().join(".gitlab-ci.yml")).unwrap();
    assert_eq!(after, text);
}

#[test]
fn a_file_that_cannot_be_read_is_not_reported_as_clean() {
    let deep = "[".repeat(100_000);
    for text in ["a: [b\n", &deep] {
        let dir = repo(&[(".gitlab-ci.yml", text)]);
        let (_, output, _) = lint(dir.path(), &["."]);
        assert!(output.contains("could not lint .gitlab-ci.yml"), "{output}");
        assert!(output.contains("incomplete"), "{output}");
    }
    for text in ["", "# nothing\n", "a: 1\n", "- b\n"] {
        let dir = repo(&[(".gitlab-ci.yml", text)]);
        let (_, output, code) = lint(dir.path(), &["."]);
        assert_eq!(code, Some(0), "{text:?} {output}");
    }
}

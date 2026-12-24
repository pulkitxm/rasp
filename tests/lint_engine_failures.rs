#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    assert!(status.success());
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn script(root: &Path, name: &str, body: &str) -> PathBuf {
    let path = root.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn lint(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> (Option<i32>, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GOPROXY")
        .env_remove("GOTOOLCHAIN");
    for (key, value) in env {
        _ = command.env(key, value);
    }
    let Output {
        status,
        stdout,
        stderr,
    } = command.output().unwrap();
    (
        status.code(),
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

#[test]
fn an_engine_that_cannot_run_on_a_discovered_file_fails_the_run() {
    let (_dir, root) = project(&[("app.py", "import os\n"), ("deploy.sh", "echo hi\n")]);
    let broken = script(
        &root,
        "broken-shellcheck",
        "echo 'config is invalid' >&2\nexit 2\n",
    );
    let (code, stdout, stderr) = lint(&root, &["."], &[("RASP_SHELLCHECK", &broken)]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(stdout.contains("F401"), "{stdout}");
    assert!(
        stderr.contains("rasp: shellcheck failed: config is invalid"),
        "{stderr}"
    );
}

#[test]
fn an_engine_that_cannot_run_on_a_file_named_on_the_command_line_fails_the_run() {
    let (_dir, root) = project(&[("deploy.sh", "echo hi\n")]);
    let broken = script(
        &root,
        "broken-shellcheck",
        "echo 'config is invalid' >&2\nexit 2\n",
    );
    let (code, _, stderr) = lint(&root, &["deploy.sh"], &[("RASP_SHELLCHECK", &broken)]);
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.contains("rasp: shellcheck failed: config is invalid"),
        "{stderr}"
    );
    let (code, _, stderr) = lint(&root, &[], &[("RASP_SHELLCHECK", &broken)]);
    assert_eq!(code, Some(2), "{stderr}");
}

const VET: &str = r#"case "$1" in
vet)
  echo "$GOPROXY $GOTOOLCHAIN" > "$(dirname "$0")/go-env.txt"
  echo 'go: downloading example.com/dep v1.0.0' >&2
  echo '# example.com/app' >&2
  printf '{\n\t"example.com/app": {\n\t\t"printf": [\n\t\t\t{\n\t\t\t\t"posn": "%s/main.go:3:2",\n\t\t\t\t"message": "fmt.Printf call needs 1 arg but has 0 args"\n\t\t\t}\n\t\t]\n\t}\n}\n' "$PWD" >&2
  exit 1
  ;;
mod) exit 0 ;;
esac
exit 0
"#;

fn go_project() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let (dir, root) = project(&[
        ("go.mod", "module example.com/app\n\ngo 1.22\n"),
        ("main.go", "package main\n\nfunc main() {\n}\n"),
    ]);
    let go = script(&root, "fake-go", VET);
    (dir, root, go)
}

#[test]
fn go_vet_findings_survive_download_lines_on_stderr() {
    let (_dir, root, go) = go_project();
    let (code, stdout, stderr) = lint(&root, &["."], &[("RASP_GO", &go)]);
    assert!(stdout.contains("govet/printf"), "{stdout}{stderr}");
    assert!(!stderr.contains("go vet"), "{stderr}");
    assert_eq!(code, Some(1), "{stdout}{stderr}");
}

#[test]
fn go_compile_errors_are_findings_next_to_those_of_other_packages() {
    let (_dir, root, _) = go_project();
    let compile = r#"if [ "$1" = vet ]; then
  echo '# example.com/app/api [example.com/app/api.test]' >&2
  echo 'vet: api/a.go:3:23: undefined: missing' >&2
  echo '# example.com/app/db' >&2
  echo 'db/b.go:4:1: missing return' >&2
  echo 'db/b.go:4:1: missing return' >&2
fi
"#;
    let alone = script(&root, "alone-go", &format!("{compile}[ \"$1\" = mod ]\n"));
    let both = script(&root, "both-go", &format!("{compile}{VET}"));
    let clean = script(
        &root,
        "clean-go",
        &format!("[ \"$1\" = vet ] && echo '{{}}'\n{compile}[ \"$1\" = mod ]\n"),
    );
    for (go, printf) in [(alone, false), (both, true), (clean, false)] {
        let (code, stdout, stderr) = lint(
            &root,
            &["--output-format", "json", "."],
            &[("RASP_GO", &go)],
        );
        assert_eq!(code, Some(1), "{stdout}{stderr}");
        let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(report["summary"]["complete"], true, "{stdout}{stderr}");
        let found: Vec<String> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["rule"] == "govet/compile")
            .map(|d| {
                format!(
                    "{}:{}:{} {}",
                    d["path"].as_str().unwrap(),
                    d["line"],
                    d["column"],
                    d["message"].as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                "api/a.go:3:23 undefined: missing",
                "db/b.go:4:1 missing return"
            ]
        );
        assert_eq!(stdout.contains("govet/printf"), printf, "{stdout}");
    }
}

#[test]
fn a_go_package_that_vet_cannot_build_is_reported_next_to_the_findings() {
    let (_dir, root, _) = go_project();
    let broken = r#"if [ "$1" = vet ]; then
  echo '# runtime/cgo' >&2
  echo 'cgo: C compiler "gcc" not found' >&2
  echo '# example.com/dep' >&2
  echo '/elsewhere/dep.go:3:4: undefined: gone' >&2
  echo '# example.com/app/api' >&2
  echo 'api/a.go:3:23: not enough arguments in call to f' >&2
  echo '	have ()' >&2
  echo '	want (int)' >&2
fi
"#;
    let go = script(&root, "fake-go", &format!("{broken}{VET}"));
    let (_, stdout, stderr) = lint(&root, &["."], &[("RASP_GO", &go)]);
    assert!(stdout.contains("govet/printf"), "{stdout}{stderr}");
    assert!(
        stdout.contains("not enough arguments in call to f; have (); want (int)"),
        "{stdout}{stderr}"
    );
    assert!(!stdout.contains("elsewhere"), "{stdout}{stderr}");
    assert!(
        stderr.contains("could not lint go.mod: go vet failed in")
            && stderr.contains("C compiler \"gcc\" not found"),
        "{stderr}"
    );
}

#[test]
fn a_compile_error_in_the_root_package_of_a_nested_module_has_the_path_of_its_file() {
    let (_dir, root) = project(&[
        ("svc/go.mod", "module example.com/svc\n\ngo 1.22\n"),
        ("svc/main.go", "package main\n\nfunc main() { gone() }\n"),
    ]);
    let go = script(
        &root,
        "fake-go",
        r#"if [ "$1" = vet ]; then
  echo '# example.com/svc' >&2
  echo 'vet: ./main.go:3:15: undefined: gone' >&2
  echo '	have (int | string)' >&2
  echo 'In file included from ./a.h:1,' >&2
  echo '                 from ./main.go:3:' >&2
  echo './main.go:3:11: fatal error: nope.h: No such file or directory' >&2
  echo '    3 | // #include <nope.h>' >&2
  echo '      |           ^~~~~~~~' >&2
  echo 'compilation terminated.' >&2
  echo '1 error generated.' >&2
  exit 1
fi
"#,
    );
    let (code, stdout, stderr) = lint(
        &root,
        &["--output-format", "concise", "."],
        &[("RASP_GO", &go)],
    );
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(
        stdout.contains(
            "svc/main.go:3:11: error [govet/compile] fatal error: nope.h: No such file or directory\nsvc/main.go:3:15: error [govet/compile] undefined: gone; have (int | string)\n"
        ),
        "{stdout}{stderr}"
    );
    assert!(!stderr.contains("could not lint"), "{stderr}");
}

#[test]
fn a_go_package_that_fails_with_only_a_heading_is_reported() {
    let (_dir, root, _) = go_project();
    let broken = r#"if [ "$1" = vet ]; then
  echo '# example.com/app/api' >&2
  echo 'cgo: gcc errors for preamble:' >&2
  echo '	no such tool' >&2
  echo '# example.com/app/web' >&2
  echo 'web/a.go:3:23: undefined: gone' >&2
fi
"#;
    let go = script(&root, "fake-go", &format!("{broken}{VET}"));
    let (_, stdout, stderr) = lint(&root, &["."], &[("RASP_GO", &go)]);
    assert!(stdout.contains("govet/printf"), "{stdout}{stderr}");
    assert!(
        stderr.contains("could not lint go.mod: go vet failed in")
            && stderr.contains("cgo: gcc errors for preamble:"),
        "{stderr}"
    );
}

#[test]
fn a_go_module_that_cannot_be_checked_keeps_the_findings_of_the_others() {
    let (_dir, root) = project(&[
        ("a/go.mod", "module example.com/a\n\ngo 1.22\n"),
        ("a/main.go", "package main\n\nfunc main() {}\n"),
        ("b/go.mod", "module example.com/b\n\ngo 1.22\n"),
        ("b/main.go", "package main\n\nfunc main() {\n}\n"),
    ]);
    let broken = r#"if [ "$1" = vet ] && [ "${PWD##*/}" = a ]; then
  echo 'main.go:3:2: module lookup disabled by GOPROXY=off' >&2
  exit 1
fi
"#;
    let go = script(&root, "fake-go", &format!("{broken}{VET}"));
    let (code, stdout, stderr) = lint(&root, &["."], &[("RASP_GO", &go)]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("b/main.go"), "{stdout}{stderr}");
    assert!(stdout.contains("govet/printf"), "{stdout}{stderr}");
    assert!(
        stderr.contains("warning: go vet could not lint a/go.mod: go vet failed in"),
        "{stderr}"
    );
}

#[test]
fn a_syntax_error_does_not_hide_that_the_other_packages_were_not_vetted() {
    let (_dir, root) = project(&[
        ("go.mod", "module example.com/app\n\ngo 1.22\n"),
        ("a/a.go", "package a\n\nfunc size( {\n"),
        ("b/b.go", "package b\n\nfunc Size() int { return 1 }\n"),
        ("rasp.toml", "[rules]\n\"govet/compile\" = \"error\"\n"),
    ]);
    let go = script(
        &root,
        "fake-go",
        "echo 'b/b.go:3:2: module lookup disabled by GOPROXY=off' >&2\nexit 1\n",
    );
    let env = [("RASP_GO", go.as_path())];
    let (code, stdout, stderr) = lint(&root, &["--output-format", "json", "."], &env);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    let report: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(report["diagnostics"][0]["path"], "a/a.go", "{report}");
    assert_eq!(report["summary"]["complete"], false, "{report}");
    assert!(stderr.contains("could not lint go.mod"), "{stderr}");
    std::fs::write(
        root.join("rasp.toml"),
        "[rules]\n\"govet/compile\" = \"off\"\n",
    )
    .unwrap();
    let (_, stdout, stderr) = lint(&root, &["."], &env);
    assert!(!stdout.contains("no problems"), "{stdout}{stderr}");
    assert!(stderr.contains("could not lint go.mod"), "{stderr}");
}

#[test]
fn go_vet_findings_survive_a_go_mod_tidy_that_cannot_run() {
    let (_dir, root, _) = go_project();
    let offline = r#"if [ "$1" = mod ]; then
  echo 'go: example.com/dep@v1.0.0: module lookup disabled by GOPROXY=off' >&2
  exit 1
fi
"#;
    let go = script(&root, "fake-go", &format!("{offline}{VET}"));
    let (code, stdout, stderr) = lint(&root, &["."], &[("RASP_GO", &go)]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("govet/printf"), "{stdout}{stderr}");
    assert!(
        stderr.contains("warning: go vet could not lint go.mod: go mod tidy failed in"),
        "{stderr}"
    );
}

#[test]
fn go_runs_offline_unless_online_is_passed() {
    let (_dir, root, go) = go_project();
    let seen = root.join("go-env.txt");
    let (first, _, _) = lint(&root, &["."], &[("RASP_GO", &go)]);
    assert_eq!(first, Some(1));
    assert_eq!(std::fs::read_to_string(&seen).unwrap().trim(), "off local");
    let (online, _, _) = lint(&root, &["--online", "."], &[("RASP_GO", &go)]);
    assert_eq!(online, Some(1));
    assert_eq!(std::fs::read_to_string(&seen).unwrap().trim(), "");
}

#[test]
fn go_that_needs_a_download_says_how_to_fix_it() {
    let (_dir, root, _) = go_project();
    let go = script(
        &root,
        "offline-go",
        "echo 'go: example.com/dep@v1.0.0: module lookup disabled by GOPROXY=off' >&2\nexit 1\n",
    );
    let (code, stdout, stderr) = lint(&root, &["."], &[("RASP_GO", &go)]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    assert!(
        stderr.contains(
            "warning: go vet could not run, so its files were not linted: go vet failed in"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("module lookup disabled by GOPROXY=off; rasp lint runs Go offline, so run `go mod download` first or pass --online"), "{stderr}");
}

#[cfg(feature = "sql")]
#[test]
fn a_sql_file_that_is_not_utf8_leaves_the_other_sql_files_linted() {
    let (_dir, root) = project(&[("good.sql", "SELECT a  from t\n")]);
    std::fs::write(root.join("latin.sql"), b"SELECT 'cafe\xe9'\n").unwrap();
    for args in [&["."][..], &["--fix", "."][..]] {
        std::fs::write(root.join("good.sql"), "SELECT a  from t\n").unwrap();
        let (_, stdout, stderr) = lint(&root, args, &[]);
        assert!(
            stderr.contains("sqruff could not lint latin.sql: stream did not contain valid UTF-8"),
            "{args:?}: {stderr}"
        );
        if args.contains(&"--fix") {
            assert_eq!(
                std::fs::read_to_string(root.join("good.sql")).unwrap(),
                "SELECT a FROM t\n"
            );
        } else {
            assert!(stdout.contains("sqruff/CP01"), "{stdout}");
        }
    }
}

#[test]
fn a_fixer_that_cannot_run_leaves_the_other_languages_fixed_and_reported() {
    let (_dir, root) = project(&[
        ("app.py", "import os\nx = y\n"),
        ("app.rb", "x = 1\n"),
        ("other.rb", "x = 1\n"),
    ]);
    let broken = script(
        &root,
        "broken-rubocop",
        "echo 'Unable to find gem rubocop-example' >&2\necho 'config_loader.rb:385: in gem' >&2\nexit 2\n",
    );
    let env: &[(&str, &Path)] = &[("RASP_RUBOCOP", &broken)];
    let (code, stdout, stderr) = lint(&root, &["--fix", "."], env);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert_eq!(
        std::fs::read_to_string(root.join("app.py")).unwrap(),
        "x = y\n"
    );
    assert!(stdout.contains("F821"), "{stdout}");
    assert_eq!(
        stderr
            .lines()
            .filter(|line| line.contains("rubocop"))
            .collect::<Vec<_>>(),
        ["rasp: rubocop failed: Unable to find gem rubocop-example"],
        "{stderr}"
    );
    let (code, _, stderr) = lint(&root, &["--fix", "app.rb"], env);
    assert_eq!(code, Some(2), "{stderr}");
}

#[test]
fn a_tool_that_lints_but_cannot_fix_is_named() {
    let (_dir, root) = project(&[("app.py", "import os\n"), ("app.rb", "x = 1\n")]);
    let broken = script(
        &root,
        "broken-rubocop",
        "case \"$*\" in *--autocorrect*) echo 'no space left' >&2; exit 2;; esac\nfor arg; do case \"$arg\" in --out=*) echo '{\"files\":[]}' > \"${arg#--out=}\";; esac; done\n",
    );
    let (code, stdout, stderr) = lint(&root, &["--fix", "."], &[("RASP_RUBOCOP", &broken)]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stderr.contains("warning: rubocop could not fix its files: rubocop --autocorrect"),
        "{stderr}"
    );
    assert!(stdout.contains("incomplete"), "{stdout}");
}

#[test]
fn c_warnings_of_a_clean_go_vet_are_not_errors() {
    let (_dir, root, _) = go_project();
    let warned = r#"if [ "$1" = vet ]; then
  echo '# example.com/app' >&2
  echo "./main.go:7:39: warning: incompatible pointer types initializing 'int *' with an expression of type 'long *' [-Wincompatible-pointer-types]" >&2
  echo '    7 | long l = 5; int *p = &l;' >&2
  echo '      |                      ^~' >&2
  echo './main.go:3:2: warning: "careful here" [-W#warnings]' >&2
  echo './main.go:2:1: note: expanded from here' >&2
  echo '1 warning generated.' >&2
  echo '{}' >&2
fi
"#;
    let go = script(&root, "warning-go", warned);
    let (code, stdout, stderr) = lint(&root, &["."], &[("RASP_GO", &go)]);
    assert!(!stdout.contains("govet/compile"), "{stdout}{stderr}");
    assert!(!stderr.contains("go vet failed"), "{stdout}{stderr}");
    assert_eq!(code, Some(0), "{stdout}{stderr}");
}

#[test]
fn a_c_warning_next_to_a_go_error_is_not_an_error() {
    let (_dir, root, _) = go_project();
    let mixed = r#"if [ "$1" = vet ]; then
  echo '# example.com/app' >&2
  echo './main.go:7:39: warning: unused variable [-Wunused-variable]' >&2
  echo 'vet: ./main.go:3:2: undefined: missing' >&2
  exit 1
fi
"#;
    let go = script(&root, "mixed-go", mixed);
    let (code, stdout, stderr) = lint(&root, &["."], &[("RASP_GO", &go)]);
    assert!(stdout.contains("undefined: missing"), "{stdout}{stderr}");
    assert!(!stdout.contains("unused variable"), "{stdout}{stderr}");
    assert_eq!(code, Some(1), "{stdout}{stderr}");
}

#[test]
fn a_crate_that_clippy_did_not_reach_is_never_clean() {
    let manifest = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n")
    };
    let returns = "pub fn double(x: i32) -> i32 {\n    return x * 2;\n}\n";
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"cart\", \"price\", \"stock\"]\nresolver = \"3\"\n",
        ),
        (".gitignore", "/target\n/Cargo.lock\n"),
        ("cart/Cargo.toml", &manifest("cart")),
        ("cart/src/lib.rs", returns),
        ("price/Cargo.toml", &manifest("price")),
        (
            "price/build.rs",
            "fn main() {\n    panic!(\"no protoc\");\n}\n",
        ),
        ("price/src/lib.rs", returns),
        ("stock/Cargo.toml", &manifest("stock")),
        (
            "stock/src/lib.rs",
            "#![deny(clippy::needless_return)]\npub mod shelf;\npub fn double(x: i32) -> i32 {\n    return x * 2;\n}\n",
        ),
        ("stock/src/shelf.rs", "pub const SIZE: usize = 4;\n"),
    ]);
    let not_checked = "clippy could not lint price/src/lib.rs: cargo clippy failed in";

    let (code, stdout, stderr) = lint(&root, &["price/src/lib.rs"], &[]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(stderr.contains(not_checked), "{stdout}{stderr}");

    let (code, stdout, stderr) = lint(&root, &["cart/src/lib.rs"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    assert!(stdout.contains("clippy/needless_return"), "{stdout}");
    assert!(!stderr.contains("could not lint"), "{stdout}{stderr}");

    let (code, stdout, stderr) = lint(&root, &["stock/src/shelf.rs"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    assert!(!stderr.contains("could not lint"), "{stdout}{stderr}");

    let (code, stdout, stderr) = lint(&root, &["--output-format", "json"], &[]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("\"complete\": false"), "{stdout}");
    assert!(stdout.contains(not_checked), "{stdout}");
    assert!(!stdout.contains("could not lint cart"), "{stdout}");
    assert!(!stdout.contains("could not lint stock"), "{stdout}");
}

#[test]
fn a_target_that_clippy_did_not_reach_is_named_in_every_workspace() {
    let manifest = |name: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n"
        )
    };
    let denied = "#![deny(clippy::needless_return)]\npub mod shelf;\npub fn double(x: i32) -> i32 {\n    return x * 2;\n}\n";
    let (_dir, root) = project(&[
        ("a/Cargo.toml", &manifest("a")),
        ("a/build.rs", "fn main() {\n    panic!(\"no protoc\");\n}\n"),
        ("a/src/lib.rs", "pub const SIZE: usize = 4;\n"),
        ("b/Cargo.toml", &manifest("b")),
        ("b/src/lib.rs", denied),
        ("b/src/shelf.rs", "pub const SIZE: usize = 4;\n"),
        (
            "b/src/main.rs",
            "#[path = \"flags.rs\"]\nmod options;\nfn main() {}\n",
        ),
        ("b/src/flags.rs", "pub const SIZE: usize = 4;\n"),
        (".gitignore", "target\nCargo.lock\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &[], &[]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("clippy/needless_return"), "{stdout}");
    for unlinted in ["a/src/lib.rs", "b/src/main.rs"] {
        let message = format!("clippy could not lint {unlinted}: ");
        assert!(stderr.contains(&message), "{stdout}{stderr}");
    }
    for (file, expected) in [
        ("b/src/shelf.rs", Some(0)),
        ("b/src/main.rs", Some(2)),
        ("b/src/flags.rs", Some(2)),
    ] {
        let (code, stdout, stderr) = lint(&root, &[file], &[]);
        assert_eq!(code, expected, "{file}: {stdout}{stderr}");
    }
}

#[test]
fn a_fix_reaches_nothing_through_a_link_to_another_kind_of_file() {
    let text = "SELECT a  from t\n";
    let (_dir, root) = project(&[("notes.txt", text), ("sub/a.sql", text)]);
    std::os::unix::fs::symlink("../notes.txt", root.join("sub/b.sql")).unwrap();
    let (_, stdout, stderr) = lint(&root, &["--fix", "sub"], &[]);
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    assert_ne!(read("sub/a.sql"), text, "{stdout}{stderr}");
    assert_eq!(read("notes.txt"), text, "{stdout}{stderr}");
}

#[test]
fn a_named_file_that_is_missing_or_unreadable_by_name_fails_and_changes_nothing() {
    use std::os::unix::ffi::OsStrExt as _;
    let text = "SELECT a  from t\n";
    let (_dir, root) = project(&[("a.js", "let a = 1;\nexport { a };\n"), ("sub/a.sql", text)]);
    let lint_in_sub = |name: &[u8]| {
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--fix"])
            .arg(std::ffi::OsStr::from_bytes(name))
            .current_dir(root.join("sub"))
            .output()
            .unwrap()
    };
    let mut names: Vec<&[u8]> = vec![b"../gone.js", b"gone.js", b"gone.sql"];
    if std::fs::write(
        root.join("sub")
            .join(std::ffi::OsStr::from_bytes(b"x\xff.sql")),
        text,
    )
    .is_ok()
    {
        names.push(b"x\xff.sql");
    }
    for name in names {
        let output = lint_in_sub(name);
        assert!(!output.status.success(), "{output:?}");
        let after = std::fs::read_to_string(root.join("sub/a.sql")).unwrap();
        assert_eq!(after, text, "{output:?}");
    }
    std::fs::write(root.join("sub/-y.sql"), text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", "--", "-y.sql"])
        .current_dir(root.join("sub"))
        .output()
        .unwrap();
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    assert_ne!(read("sub/-y.sql"), text, "{output:?}");
    assert_eq!(read("sub/a.sql"), text, "{output:?}");
}

#[test]
fn a_named_link_is_linted_by_its_own_name_and_never_widens_the_run() {
    let broken = "FROM alpine\nRUN cd /tmp\n";
    let (_dir, root) = project(&[("notes.txt", broken), ("setup.sh", "echo $1\n")]);
    std::os::unix::fs::symlink("notes.txt", root.join("Dockerfile")).unwrap();
    std::os::unix::fs::symlink("gone.sh", root.join("lost.sh")).unwrap();
    std::os::unix::fs::symlink("gone.js", root.join("lost.js")).unwrap();

    let (code, stdout, stderr) = lint(&root, &["Dockerfile"], &[]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("Dockerfile"), "{stdout}{stderr}");
    assert!(stdout.contains("hadolint/"), "{stdout}{stderr}");

    let (code, stdout, stderr) = lint(&root, &["lost.sh"], &[]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(stderr.contains("no such path lost.sh"), "{stdout}{stderr}");
    for name in ["gone.js", "lost.js"] {
        let (code, stdout, stderr) = lint(&root, &[name], &[]);
        assert_eq!(code, Some(1), "{stdout}{stderr}");
        assert!(stdout.contains("No files found"), "{stdout}{stderr}");
        assert!(!stdout.contains("setup.sh"), "{stdout}{stderr}");
    }
}

#[test]
fn a_target_that_shares_a_wrong_module_with_another_one_is_linted() {
    let wrong = "pub fn one() -> i32 {\n    return 1;\n}\n";
    let test = "mod common;\n\n#[test]\nfn one() {\n    assert_eq!(common::one(), 1);\n}\n";
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.clippy]\nneedless_return = \"deny\"\n",
        ),
        (".gitignore", "target\nCargo.lock\n"),
        ("src/lib.rs", ""),
        ("tests/a.rs", test),
        ("tests/b.rs", test),
        ("tests/common/mod.rs", wrong),
    ]);
    let (code, stdout, stderr) = lint(&root, &["tests/a.rs", "tests/b.rs"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
}

#[test]
fn unit_tests_that_were_not_built_are_never_clean() {
    let manifest = "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
    let (_dir, root) = project(&[
        ("Cargo.toml", manifest),
        (".gitignore", "target\nCargo.lock\n"),
        (
            "src/lib.rs",
            "pub mod shelf;\n#[cfg(test)]\nmod good;\n#[cfg(test)]\nmod wrong;\n",
        ),
        ("src/shelf.rs", "pub const SIZE: usize = 4;\n"),
        ("src/good.rs", "const SIZE: usize = 4;\n"),
        ("src/wrong.rs", "const SIZE: usize = \"4\";\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &["src/good.rs"], &[]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(
        stderr.contains("clippy could not lint src/lib.rs: its unit tests were not built: "),
        "{stdout}{stderr}"
    );
    for path in ["src/shelf.rs", "src/lib.rs"] {
        let (code, stdout, stderr) = lint(&root, &[path], &[]);
        assert_eq!(code, Some(0), "{path}: {stdout}{stderr}");
    }
}

#[test]
fn a_crate_that_two_workspaces_build_is_reported_once_and_each_broken_one_is_named() {
    let manifest = |name: &str, more: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n{more}"
        )
    };
    let gone = "\n[dependencies]\ngone = { path = \"../gone\" }\n";
    let (_dir, root) = project(&[
        ("cart/Cargo.toml", &manifest("cart", "")),
        (
            "cart/src/lib.rs",
            "pub fn one() -> i32 {\n    let unused = 1;\n    1\n}\n",
        ),
        (
            "cart/fuzz/Cargo.toml",
            &manifest("fuzz", "\n[dependencies]\ncart = { path = \"..\" }\n"),
        ),
        ("cart/fuzz/src/lib.rs", ""),
        ("x/Cargo.toml", &manifest("x", gone)),
        ("x/src/lib.rs", ""),
        ("y/Cargo.toml", &manifest("y", gone)),
        ("y/src/lib.rs", ""),
        (".gitignore", "target\nCargo.lock\n"),
    ]);
    let (_, stdout, stderr) = lint(&root, &["--output-format", "concise", "cart"], &[]);
    assert_eq!(
        stdout.matches("unused_variables").count(),
        1,
        "{stdout}{stderr}"
    );
    let (code, stdout, stderr) = lint(&root, &["x", "y"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    for name in ["x", "y"] {
        let message = format!("clippy could not lint {name}/Cargo.toml: ");
        assert!(stderr.contains(&message), "{stdout}{stderr}");
    }
}

#[test]
fn a_dev_dependency_that_does_not_build_hides_no_unit_tests() {
    let manifest = |name: &str, more: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{more}")
    };
    let dev = "\n[dev-dependencies]\nhelper = { path = \"../helper\" }\n\n[workspace]\n";
    let inline = "pub mod plain;\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn works() {\n        let unused = 1;\n    }\n}\n";
    let denied = "#![deny(clippy::needless_return)]\n#[cfg(test)]\nmod tests;\n\npub fn one() -> i32 {\n    return 1;\n}\n";
    let (_dir, root) = project(&[
        ("helper/Cargo.toml", &manifest("helper", "")),
        (
            "helper/build.rs",
            "fn main() {\n    panic!(\"no libfoo\");\n}\n",
        ),
        ("helper/src/lib.rs", ""),
        ("cart/Cargo.toml", &manifest("cart", dev)),
        ("cart/src/lib.rs", inline),
        ("cart/src/plain.rs", "pub const SIZE: usize = 4;\n"),
        ("shop/Cargo.toml", &manifest("shop", dev)),
        ("shop/src/lib.rs", denied),
        ("shop/src/tests.rs", "const SIZE: usize = 4;\n"),
        (".gitignore", "target\nCargo.lock\n"),
    ]);
    let message = "clippy could not lint cart/src/lib.rs: its unit tests were not built: ";
    for (path, expected) in [("cart", 0), ("cart/src/lib.rs", 2)] {
        let (code, stdout, stderr) = lint(&root, &[path], &[]);
        assert_eq!(code, Some(expected), "{path}: {stdout}{stderr}");
        assert!(stderr.contains(message), "{path}: {stdout}{stderr}");
    }
    for (path, expected) in [
        ("cart/src/plain.rs", 0),
        ("shop/src/tests.rs", 2),
        ("shop", 1),
    ] {
        let (code, stdout, stderr) = lint(&root, &[path], &[]);
        assert_eq!(code, Some(expected), "{path}: {stdout}{stderr}");
        let is_named = stderr.contains("could not lint shop/src/lib.rs: its unit tests");
        assert_eq!(
            is_named,
            path.starts_with("shop"),
            "{path}: {stdout}{stderr}"
        );
    }
}

#[test]
fn a_target_is_named_when_a_feature_that_another_manifest_asks_for_turns_it_on() {
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[features]\ntools = []\nunused = []\n\n[dev-dependencies]\ncart = { path = \".\", features = [\"tools\"] }\n\n[[test]]\nname = \"on\"\nrequired-features = [\"tools\"]\n\n[[test]]\nname = \"off\"\nrequired-features = [\"unused\"]\n",
        ),
        (".gitignore", "target\nCargo.lock\n"),
        ("build.rs", "fn main() {}\n"),
        ("src/lib.rs", "pub const SIZE: usize = \"4\";\n"),
        ("tests/on.rs", "fn main() {}\n"),
        ("tests/off.rs", "fn main() {}\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &["tests/on.rs"], &[]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    assert!(stderr.contains("could not lint tests/on.rs: "), "{stderr}");
    let (code, stdout, stderr) = lint(&root, &["tests/off.rs"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
}

#[test]
fn a_library_whose_tests_break_another_rule_than_its_code_is_linted() {
    let manifest = "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.rust]\nwarnings = \"deny\"\n";
    let library = "fn helper() -> usize {\n    4\n}\n\npub mod plain;\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn works() {\n        let unused = super::helper();\n    }\n}\n";
    let (_dir, root) = project(&[
        ("Cargo.toml", manifest),
        (".gitignore", "target\nCargo.lock\n"),
        ("src/lib.rs", library),
        ("src/plain.rs", "pub const SIZE: usize = 4;\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &["src/lib.rs"], &[]);
    assert_eq!(code, Some(1), "{stdout}{stderr}");
    assert!(stdout.contains("dead_code"), "{stdout}{stderr}");
    assert!(stdout.contains("unused_variables"), "{stdout}{stderr}");
    assert!(!stderr.contains("could not lint"), "{stdout}{stderr}");
    let wrong = library.replace("super::helper()", "\"4\" - 1");
    std::fs::write(root.join("src/lib.rs"), wrong).unwrap();
    let (code, stdout, stderr) = lint(&root, &["src/plain.rs"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
}

#[test]
fn a_denied_lint_with_an_error_number_does_not_hide_the_other_files() {
    let manifest = "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.rust]\nunsafe_op_in_unsafe_fn = \"deny\"\n";
    let raw = "/// # Safety\n/// The place must hold two numbers.\npub unsafe fn get(place: *const u8) -> u8 {\n    let first = *place;\n    first + *place.add(1)\n}\n";
    let (_dir, root) = project(&[
        ("Cargo.toml", manifest),
        (".gitignore", "target\nCargo.lock\n"),
        ("src/lib.rs", "pub mod plain;\npub mod raw;\n"),
        ("src/plain.rs", "pub const SIZE: usize = 4;\n"),
        ("src/raw.rs", raw),
    ]);
    for (path, expected) in [("src/plain.rs", 0), ("src/raw.rs", 1), (".", 1)] {
        let (code, stdout, stderr) = lint(&root, &[path], &[]);
        assert_eq!(code, Some(expected), "{path}: {stdout}{stderr}");
        assert!(!stderr.contains("could not lint"), "{path}: {stderr}");
    }
    let wrong = format!("{raw}pub fn first(place: *const u8) -> u8 {{\n    place.read()\n}}\n");
    std::fs::write(root.join("src/raw.rs"), wrong).unwrap();
    let (code, stdout, stderr) = lint(&root, &["src/plain.rs"], &[]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
}

#[test]
fn an_error_that_tests_word_in_another_way_is_still_in_both_builds() {
    let manifest = "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.rust]\nunused_imports = \"deny\"\n";
    let wrong = "pub trait Store {}\npub struct Real;\nimpl Store for Real {}\npub struct Wrong;\n#[cfg(test)]\npub struct Mock;\n#[cfg(test)]\nimpl Store for Mock {}\nfn need(_: impl Store) {}\npub fn run() {\n    need(Wrong);\n}\n";
    let (_dir, root) = project(&[
        ("Cargo.toml", manifest),
        (".gitignore", "target\nCargo.lock\n"),
        ("build.rs", "fn main() {}\n"),
        ("src/lib.rs", "pub mod a;\npub mod b;\npub mod c;\n"),
        ("src/a.rs", wrong),
        ("src/b.rs", "use std::fmt::Debug;\n"),
        ("src/c.rs", "pub const SIZE: usize = 4;\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &["src/c.rs"], &[]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
}

#[test]
fn text_of_a_project_that_reads_like_a_note_of_rustc_changes_nothing() {
    let manifest = "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
    let library = "use std::collections::HashMap;\n\npub fn help(name: &str) -> &'static str {\n    if name == \"colour\" {\n        \"on by default\"\n    } else {\n        \"\"\n    }\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn helps() {\n        let wanted = HashMap::from([(\"colour\", \"on by default\")]);\n        assert_eq!(help(\"colour\"), wanted[\"colour\"]);\n    }\n}\n";
    let (_dir, root) = project(&[
        ("Cargo.toml", manifest),
        (".gitignore", "target\nCargo.lock\n"),
        ("src/lib.rs", library),
    ]);
    let (code, stdout, stderr) = lint(&root, &["--fix"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let after = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    assert_eq!(after, library, "{stdout}{stderr}");
}

#[test]
fn code_that_clippy_refused_is_linted_when_only_its_tests_do_not_compile() {
    let manifest = "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.clippy]\nlen_zero = \"deny\"\nredundant_field_names = \"deny\"\n\n[lints.rust]\nunused_variables = \"deny\"\n";
    let library = "pub mod plain;\n#[cfg(test)]\nmod tests;\npub struct Item {\n    pub size: usize,\n}\npub fn needs<T: Clone + Default>(_: &T) {}\npub fn blank(text: &str) -> bool {\n    text.len() == 0\n}\npub fn idle() {\n    let unused = 1;\n}\n";
    let (_dir, root) = project(&[
        ("Cargo.toml", manifest),
        (".gitignore", "target\nCargo.lock\n"),
        ("build.rs", "fn main() {}\n"),
        ("src/lib.rs", library),
        ("src/plain.rs", "pub const SIZE: usize = 4;\n"),
        (
            "src/tests.rs",
            "use super::*;\n#[test]\nfn works() {\n    needs(&Item { size: 4 });\n}\n",
        ),
    ]);
    for (path, expected) in [("src/plain.rs", 0), ("src/lib.rs", 1)] {
        let (code, stdout, stderr) = lint(&root, &[path], &[]);
        assert_eq!(code, Some(expected), "{path}: {stdout}{stderr}");
        assert!(!stderr.contains("could not lint"), "{path}: {stderr}");
    }
    let wrong = library.replace(
        "    text.len() == 0\n}\n",
        "    \"\"\n}\npub fn item(size: usize) -> Item {\n    Item { size: size }\n}\n",
    );
    std::fs::write(root.join("src/lib.rs"), wrong).unwrap();
    std::fs::write(root.join("src/tests.rs"), "fn (\n").unwrap();
    let (code, stdout, stderr) = lint(&root, &["src/plain.rs"], &[]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
}

#[test]
fn a_lint_that_is_an_error_by_default_does_not_hide_the_other_files() {
    let library = "pub mod plain;\npub enum Way {\n    Up,\n    Down,\n}\npub fn go(way: &Way) -> u8 {\n    match way {\n        Up => 1,\n    }\n}\npub fn back(way: &Way) -> u8 {\n    match way {\n        Down => 1,\n    }\n}\n";
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        (".gitignore", "target\nCargo.lock\n"),
        ("src/lib.rs", library),
        ("src/plain.rs", "pub const SIZE: usize = 4;\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &["src/plain.rs"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
}

#[test]
fn a_denied_lint_in_tests_that_do_not_compile_does_not_hide_the_code() {
    let library = "#![deny(warnings)]\npub mod plain;\npub fn add(x: u8) -> u8 {\n    x + 0\n}\n#[cfg(test)]\nmod tests {\n    use super::*;\n    use std::collections::HashMap;\n    #[test]\n    fn adds() {\n        let sum: String = add(1);\n    }\n}\n";
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"cart\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        ),
        (".gitignore", "target\nCargo.lock\n"),
        ("src/lib.rs", library),
        ("src/plain.rs", "pub const SIZE: usize = 4;\n"),
    ]);
    let (code, stdout, stderr) = lint(&root, &["src/plain.rs"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
}

#[test]
fn the_features_that_dev_dependencies_ask_for_stay_on_without_the_tests() {
    let manifest = |name: &str, more: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{more}")
    };
    let cart = "#![deny(warnings)]\nuse std::collections::HashMap;\npub mod plain;\n#[cfg(feature = \"extra\")]\npub mod extra;\n";
    let shop = "#![deny(clippy::all)]\npub mod plain;\npub fn go(text: &str) -> bool {\n    cart::go();\n    text.len() == 0\n}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn goes() {\n        let _: u8 = \"a\";\n    }\n}\n";
    let asks = "\n[dependencies]\ncart = { path = \"../cart\" }\n\n[dev-dependencies]\ncart = { path = \"../cart\", features = [\"extra\"] }\n";
    let plain = "pub const SIZE: usize = 4;\n";
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"cart\", \"shop\"]\nresolver = \"2\"\n",
        ),
        (".gitignore", "target\nCargo.lock\n"),
        (
            "cart/Cargo.toml",
            &manifest("cart", "\n[features]\nextra = []\n"),
        ),
        ("cart/build.rs", "fn main() {}\n"),
        ("cart/src/lib.rs", cart),
        ("cart/src/plain.rs", plain),
        (
            "cart/src/extra.rs",
            "pub fn number() -> u8 {\n    \"a\"\n}\n",
        ),
        ("shop/Cargo.toml", &manifest("shop", asks)),
        ("shop/src/lib.rs", shop),
        ("shop/src/plain.rs", plain),
    ]);
    let (code, stdout, stderr) = lint(&root, &["cart/src/plain.rs"], &[]);
    assert_eq!(code, Some(2), "{stdout}{stderr}");
    let working = "#[cfg(feature = \"extra\")]\npub fn go() {}\n";
    std::fs::write(root.join("cart/src/lib.rs"), working).unwrap();
    let (code, stdout, stderr) = lint(&root, &["shop/src/plain.rs"], &[]);
    assert_eq!(code, Some(0), "{stdout}{stderr}");
}

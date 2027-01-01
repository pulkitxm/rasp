#![cfg(unix)]

#[path = "support/time_limit.rs"]
mod time_limit;

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const UNKNOWN_LABEL: &str =
    "on: push\njobs:\n  a:\n    runs-on: no-such-label\n    steps:\n      - run: make\n";

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in [&[(".git/HEAD", "ref: refs/heads/main\n")], files].concat() {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn shellcheck(root: &Path, body: &str) -> PathBuf {
    let dir = root.join(".git/tools");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shellcheck");
    std::fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn lint(root: &Path, env: &[(&str, &str)]) -> (String, String) {
    let quiet = shellcheck(root, "echo '[]'\n");
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "."])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_SHELLCHECK", quiet)
        .env_remove("GITHUB_ACTIONS")
        .envs(env.iter().copied());
    let Output { stdout, stderr, .. } = command.output().unwrap();
    (
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    )
}

#[test]
fn a_file_that_cannot_be_read_does_not_hide_the_others() {
    let (_dir, root) = project(&[
        (".github/workflows/bad.yml", "on: push\n"),
        (".github/workflows/good.yml", UNKNOWN_LABEL),
        ("a/Dockerfile", "FROM alpine\n"),
        ("b/Dockerfile", "FROM debian\n"),
    ]);
    for file in [".github/workflows/bad.yml", "a/Dockerfile"] {
        std::fs::set_permissions(root.join(file), std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    if std::fs::read(root.join("a/Dockerfile")).is_ok() {
        return;
    }
    let (stdout, stderr) = lint(&root, &[]);
    assert!(stdout.contains("no-such-label"), "{stdout}{stderr}");
    assert!(stdout.contains("DL3006"), "{stdout}{stderr}");
    for unread in [
        "cannot read .github/workflows/bad.yml: permission denied",
        "cannot read a/Dockerfile: permission denied",
    ] {
        assert!(stderr.contains(unread), "{stdout}{stderr}");
    }
}

#[test]
fn a_broken_actionlint_config_is_named_with_its_workflow() {
    let (_dir, root) = project(&[
        (".github/actionlint.yaml", "paths: [\n"),
        (".github/workflows/a.yml", UNKNOWN_LABEL),
    ]);
    let (stdout, stderr) = lint(&root, &[]);
    assert!(
        stderr.contains(
            "actionlint could not lint .github/workflows/a.yml: could not parse config file"
        ),
        "{stdout}{stderr}"
    );
}

#[test]
fn a_workflow_that_expands_without_end_is_reported_next_to_the_others() {
    use std::fmt::Write as _;
    let mut bomb = String::from("a0: &a0 [x, x]\n");
    for level in 1..60 {
        writeln!(bomb, "a{level}: &a{level} [*a{0}, *a{0}]", level - 1).unwrap();
    }
    bomb.push_str("on: push\njobs:\n  a:\n    strategy: {matrix: {v: [*a59]}}\n    runs-on: ubuntu-latest\n    steps: [{run: make}]\n");
    let (_dir, root) = project(&[
        (".github/workflows/bomb.yml", &bomb),
        (".github/workflows/good.yml", UNKNOWN_LABEL),
    ]);
    let (stdout, stderr) = lint(&root, &[]);
    assert!(stdout.contains("no-such-label"), "{stdout}{stderr}");
    assert!(
        stderr.contains("rasp: actionlint could not lint .github/workflows/bomb.yml: it is too large to check completely"),
        "{stdout}{stderr}"
    );
}

#[test]
fn variables_of_replaced_tools_are_named_once() {
    let (_dir, root) = project(&[
        (".github/workflows/a.yml", UNKNOWN_LABEL),
        (".github/workflows/b.yml", UNKNOWN_LABEL),
        ("Dockerfile", "FROM alpine:3.20\n"),
    ]);
    let env = [("RASP_ACTIONLINT", "/bin/al"), ("RASP_HADOLINT", "/bin/hl")];
    let (_, stderr) = lint(&root, &env);
    for name in ["RASP_ACTIONLINT", "RASP_HADOLINT"] {
        assert_eq!(
            stderr.matches(&format!("{name} has no effect")).count(),
            1,
            "{stderr}"
        );
    }
    let (_, stderr) = lint(&root, &[]);
    assert!(!stderr.contains("has no effect"), "{stderr}");
}

#[test]
fn a_script_that_hangs_shellcheck_is_named_and_costs_a_few_limits() {
    use std::fmt::Write as _;
    let mut workflow =
        String::from("on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n");
    for step in 0..60 {
        let command = if step == 40 { "HANG" } else { "make" };
        writeln!(workflow, "      - run: {command} {step}").unwrap();
    }
    let run = |limit: u64| {
        let (_dir, root) = project(&[
            ("rasp.toml", &format!("[limits]\ntimeout = {limit}\n")),
            (".github/workflows/a.yml", &workflow),
        ]);
        let calls = tempfile::NamedTempFile::new().unwrap();
        let hangs = shellcheck(
            &root,
            &format!(
                "for file in \"$@\"; do\n  case \"$file\" in /*) grep -q HANG \"$file\" && echo >> '{}' && sleep 600 ;; esac\ndone\necho '[]'\n",
                calls.path().display()
            ),
        );
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "."])
            .current_dir(&root)
            .env("RASP_SHELLCHECK", hangs)
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let calls = std::fs::read_to_string(calls.path()).unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        (calls.lines().count(), stderr)
    };
    let (limit, (hung, stderr)) = time_limit::enough(4, run, |(_, stderr), _| {
        stderr.contains("its scripts together take more than")
    });
    assert!((1..=12).contains(&hung), "{hung} limits: {stderr}");
    let named = format!(
        "shellcheck could not lint .github/workflows/a.yml: shellcheck timed out after {limit}s on the script at line 46"
    );
    assert!(stderr.contains(&named), "{stderr}");
}

#[cfg(feature = "python")]
#[test]
fn python_steps_are_checked_by_the_builtin_rules() {
    let step = |shell: &str, body: &str| {
        format!("      - shell: {shell}\n        run: |\n          {body}\n")
    };
    let workflow = [
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n",
        &step("python", "import os"),
        &step("python {0}", "print(hello)"),
        &step("python", "print("),
        &step("python", "print(${{ github.run_id }})"),
        &step(
            "python",
            "import json; print(json.loads('${{ toJSON(github) }}'))",
        ),
        &step("bash", "import os"),
    ]
    .concat();
    let (_dir, root) = project(&[(".github/workflows/a.yml", &workflow)]);
    let (stdout, stderr) = lint(&root, &[]);
    for code in ["F401:1:8", "F821:1:7", "invalid-syntax:"] {
        assert!(stdout.contains(code), "{code}: {stdout}{stderr}");
    }
    assert_eq!(
        stdout.matches("this Python script has a problem").count(),
        3,
        "{stdout}{stderr}"
    );
}

#[test]
fn a_nested_project_with_a_changed_config_is_checked_again() {
    let nested = "sub/.github/workflows/a.yml";
    let (_dir, root) = project(&[(nested, UNKNOWN_LABEL), ("sub/.git/HEAD", "")]);
    let cache = root.join(".git/cache");
    let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
    let (stdout, stderr) = lint(&root, &env);
    assert!(stdout.contains("no-such-label"), "{stdout}{stderr}");
    std::fs::write(
        root.join("sub/.github/actionlint.yaml"),
        "self-hosted-runner: {labels: [no-such-label]}\n",
    )
    .unwrap();
    let (stdout, stderr) = lint(&root, &env);
    assert!(!stdout.contains("no-such-label"), "{stdout}{stderr}");
}

#[test]
fn a_local_action_without_its_script_is_checked_again() {
    let workflow =
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: ./act\n";
    let action = "name: a\ndescription: b\nruns:\n  using: node20\n  main: dist/index.js\n";
    let (_dir, root) = project(&[
        (".github/workflows/a.yml", workflow),
        ("act/action.yml", action),
        ("act/dist/index.js", "\n"),
    ]);
    let cache = root.join(".git/cache");
    let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
    let (stdout, stderr) = lint(&root, &env);
    assert!(!stdout.contains("does not exist"), "{stdout}{stderr}");
    std::fs::remove_file(root.join("act/dist/index.js")).unwrap();
    let (stdout, stderr) = lint(&root, &env);
    assert!(
        stdout.contains("file \"dist/index.js\" does not exist"),
        "{stdout}{stderr}"
    );
}

fn run_steps(shell: &str, scripts: &[&str]) -> String {
    let steps = scripts.iter().map(|script| {
        let script = script.replace('\n', "\n          ");
        format!("      - shell: {shell}\n        run: |\n          {script}\n")
    });
    std::iter::once("on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n".to_owned())
        .chain(steps)
        .collect()
}

fn own_shellcheck(root: &Path, body: &str) -> PathBuf {
    let own = root.join(".git/tools/own");
    std::fs::rename(shellcheck(root, body), &own).unwrap();
    own
}

#[test]
fn a_script_with_a_changed_sourced_file_is_checked_again() {
    for script in [
        ". lib/a.sh",
        "source 'lib/a.sh'",
        "cd x && . \"my lib/a.sh\"",
        ". ./my\\ a.sh",
        "# shellcheck source-path=lib\n. a.sh",
        "if . ./a\"b\".sh; then :; fi",
        ". \\\n  './a&b.sh'",
        "A=1 . ./lib/a=b.sh",
        "\\. lib/a.sh",
        "2>/dev/null . ./lib.sh",
        "2>&1 . ./lib.sh",
        "time -p . ./lib.sh",
        ">/dev/null . ./lib.sh",
        "&>/dev/null . ./lib.sh",
        ". &>/dev/null ./lib.sh",
        ". &>>log ./lib.sh",
        ". \"&x\"",
        ". '#x'",
        ". \"-x\"",
        ". \\;x",
        ">&2 . ./lib.sh",
        "{fd}>x . ./lib.sh",
        ".>/dev/null ./lib.sh",
        ".</dev/null ./lib.sh",
        "b=a\\ b . ./lib.sh",
        "PATH=$PATH:~/a\\ b . ./lib.sh",
        "s\\ource ./lib.sh",
        "sou\\\nrce ./lib.sh",
        ".\u{a0}./lib.sh",
        "\u{a0}. ./lib.sh",
        ". -- ./lib.sh",
        ". -p lib a.sh",
        ". \"$X\"",
        "( . lib/a.sh )",
    ] {
        let (_dir, root) = project(&[
            (".github/workflows/a.yml", &run_steps("bash", &[script])),
            ("state", "good\n"),
        ]);
        let checker = own_shellcheck(
            &root,
            r#"for file; do :; done
if grep -q bad state; then
  echo "[{\"file\":\"$file\",\"line\":1,\"column\":1,\"level\":\"error\",\"code\":1000,\"message\":\"bad\"}]"
else
  echo "[]"
fi
"#,
        );
        let cache = root.join(".git/cache");
        let env = [
            ("RASP_CACHE_DIR", cache.to_str().unwrap()),
            ("RASP_SHELLCHECK", checker.to_str().unwrap()),
        ];
        let (stdout, stderr) = lint(&root, &env);
        assert!(!stdout.contains("SC1000"), "{script}: {stdout}{stderr}");
        std::fs::write(root.join("state"), "bad\n").unwrap();
        let (stdout, stderr) = lint(&root, &env);
        assert!(stdout.contains("SC1000"), "{script}: {stdout}{stderr}");
    }
}

#[test]
fn a_script_that_sources_nothing_is_checked_once() {
    let scripts = [
        "docker build .\nfind . -name x\ndocker build . -t x\necho a. b",
        "cp a . && ls",
    ];
    let (_dir, root) = project(&[(".github/workflows/a.yml", &run_steps("bash", &scripts))]);
    let checker = own_shellcheck(&root, "echo run >> runs\necho '[]'\n");
    let cache = root.join(".git/cache");
    let env = [
        ("RASP_CACHE_DIR", cache.to_str().unwrap()),
        ("RASP_SHELLCHECK", checker.to_str().unwrap()),
    ];
    drop(lint(&root, &env));
    drop(lint(&root, &env));
    let runs = std::fs::read_to_string(root.join("runs")).unwrap();
    assert_eq!(runs.lines().count(), 1);
}

#[test]
fn a_file_changed_while_the_scripts_are_checked_is_looked_at_again() {
    let workflow = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: ./act\n      - run: make\n";
    let (_dir, root) = project(&[
        (".github/workflows/a.yml", workflow),
        (
            "act/action.yml",
            "name: a\ndescription: b\nruns: {using: composite, steps: []}\n",
        ),
    ]);
    let checker = own_shellcheck(&root, "echo '[' > act/action.yml\necho '[]'\n");
    let cache = root.join(".git/cache");
    let env = [
        ("RASP_CACHE_DIR", cache.to_str().unwrap()),
        ("RASP_SHELLCHECK", checker.to_str().unwrap()),
    ];
    let (stdout, stderr) = lint(&root, &env);
    assert!(!stdout.contains("could not parse"), "{stdout}{stderr}");
    let (stdout, stderr) = lint(&root, &env);
    assert!(stdout.contains("could not parse"), "{stdout}{stderr}");
}

#[test]
fn a_script_that_crashes_shellcheck_does_not_hide_the_others() {
    let workflow = run_steps("bash", &["make", "CRASH", "ls"]);
    for end in ["kill -9 $$", "exit 3"] {
        let (_dir, root) = project(&[(".github/workflows/a.yml", &workflow)]);
        let checker = own_shellcheck(
            &root,
            &format!(
                r#"found=
for file; do
  case "$file" in /*)
    if grep -q CRASH "$file"; then {end}; fi
    found="$found,{{\"file\":\"$file\",\"line\":1,\"column\":1,\"level\":\"error\",\"code\":1000,\"message\":\"bad\"}}" ;;
  esac
done
echo "[${{found#,}}]"
"#
            ),
        );
        let env = [("RASP_SHELLCHECK", checker.to_str().unwrap())];
        let (stdout, stderr) = lint(&root, &env);
        assert_eq!(stdout.matches("SC1000").count(), 2, "{stdout}{stderr}");
        assert!(
            stderr.contains("shellcheck could not lint .github/workflows/a.yml")
                && stderr.contains("on the script at line 10"),
            "{stdout}{stderr}"
        );
    }
}

#[cfg(feature = "python")]
#[test]
fn python_steps_may_be_deep_or_long() {
    let long = format!("x={}\nprint(missing)", vec!["1"; 9_000].join("+"));
    let deep = format!("{}{}", "[".repeat(3_000), "]".repeat(3_000));
    let (_dir, root) = project(&[(
        ".github/workflows/a.yml",
        &run_steps("python", &[&long, &deep, "import os"]),
    )]);
    let (stdout, stderr) = lint(&root, &[]);
    for found in ["F401", "F821:2:7"] {
        assert!(stdout.contains(found), "{found}: {stdout}{stderr}");
    }
    assert!(
        stderr.contains("the Python script at line 11 was not checked: it is nested too deeply"),
        "{stdout}{stderr}"
    );
}

#[cfg(feature = "python")]
#[test]
fn names_next_to_expressions_in_texts_are_judged() {
    let scripts = [
        "import os\nprint(missing, \"v${{ github.ref }}\")",
        "import os\nprint(missing) # x${{ github.ref }}",
        "import os\nmissing.loads('''\n${{ toJSON(github) }}\n''')",
        "import os\nx = [\n  ${{ matrix.a }}\n]\nprint(missing)",
        "import os\nif ${{ matrix.a }}: print(missing)",
        "import os\nf = lambda: ${{ matrix.a }}\nprint(missing, f)",
        "import os\nx: ${{ matrix.a }}\nprint(missing)",
        "import os\nfor x in ${{ matrix.a }}: print(missing)",
        "import os\nprint(x=${{ matrix.a }}, y=missing.${{ matrix.a }})",
    ];
    let (_dir, root) = project(&[(".github/workflows/a.yml", &run_steps("python", &scripts))]);
    let (stdout, stderr) = lint(&root, &[]);
    for code in ["F401:1:8", "F821:"] {
        assert_eq!(
            stdout.matches(code).count(),
            scripts.len(),
            "{code}: {stdout}{stderr}"
        );
    }
}

#[test]
fn an_environment_that_is_not_utf8_is_accepted() {
    use std::os::unix::ffi::OsStringExt as _;
    let (_dir, root) = project(&[(".github/workflows/a.yml", UNKNOWN_LABEL)]);
    let quiet = shellcheck(&root, "echo '[]'\n");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(&root)
        .env("RASP_SHELLCHECK", quiet)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env("BROKEN", std::ffi::OsString::from_vec(vec![0xff]))
        .env("SHELLCHECK_OPTS", std::ffi::OsString::from_vec(vec![0xff]))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("no-such-label"), "{stdout}{output:?}");
}

#[cfg(feature = "python")]
#[test]
fn expressions_in_python_steps_are_not_judged() {
    let (_dir, root) = project(&[(
        ".github/workflows/a.yml",
        &run_steps(
            "python",
            &[
                "d = {\"${{ matrix.a }}\": 1, \"${{ matrix.b }}\": 2}\nprint(d)",
                "def test_${{ matrix.a }}(): pass\ndef test_${{ matrix.b }}(): pass",
                "x${{ matrix.a }} = 1\nprint(x1)",
                "${{ env.SETUP }}\nprint(y)",
                "print(\"${{ env.F }}\" % (1, 2), \"${{ env.F }}\".format(1))",
                "a = ${{ matrix.a }}\nprint(b)",
            ],
        ),
    )]);
    let (stdout, stderr) = lint(&root, &[]);
    assert_eq!(
        stdout.matches("this Python script has a problem").count(),
        1,
        "{stdout}{stderr}"
    );
    assert!(stdout.contains("undefined name `b`") || stdout.contains("Undefined name `b`"));
}

#[test]
fn a_changed_reusable_workflow_is_seen_by_its_users() {
    let user =
        "on: push\njobs:\n  a:\n    uses: ./.github/workflows/b.yml\n    with:\n      name: x\n";
    let reusable = "on:\n  workflow_call:\n    inputs:\n      name: {type: string}\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make\n";
    let (_dir, root) = project(&[
        (".github/workflows/a.yml", user),
        (".github/workflows/b.yml", reusable),
    ]);
    let cache = root.join(".git/cache");
    let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
    let (stdout, stderr) = lint(&root, &env);
    assert!(!stdout.contains("not defined"), "{stdout}{stderr}");
    std::fs::write(
        root.join(".github/workflows/b.yml"),
        reusable.replace("name:", "other:"),
    )
    .unwrap();
    let (stdout, stderr) = lint(&root, &env);
    assert!(
        stdout.contains("a.yml") && stdout.contains("not defined"),
        "{stdout}{stderr}"
    );
}

#[cfg(feature = "python")]
#[test]
fn names_that_an_expression_may_define_are_not_judged() {
    let scripts = [
        "from x import ${{ matrix.a }}\nfoo()",
        "import ${{ matrix.a }}\nfoo()",
        "import json as ${{ matrix.a }}\nfoo()",
        "${{ matrix.a }} = 1\nfoo()",
        "a, ${{ matrix.a }} = 1, 2\nfoo()",
        "(${{ matrix.a }} := 1)\nfoo()",
        "for ${{ matrix.a }} in [1]: foo()",
        "with open('x') as ${{ matrix.a }}: foo()",
        "def ${{ matrix.a }}(): pass\nfoo()",
        "class ${{ matrix.a }}: pass\nfoo()",
        "def f(${{ matrix.a }}): foo()",
        "try: pass\nexcept OSError as ${{ matrix.a }}: foo()",
        "if True: ${{ matrix.a }}\nfoo()",
        "import os; ${{ matrix.a }}",
    ];
    let (_dir, root) = project(&[(".github/workflows/a.yml", &run_steps("python", &scripts))]);
    let (stdout, stderr) = lint(&root, &[]);
    assert!(!stdout.contains("pyflakes"), "{stdout}{stderr}");
}

#[test]
fn a_config_that_becomes_a_folder_is_reported() {
    let (_dir, root) = project(&[
        (".github/workflows/a.yml", UNKNOWN_LABEL),
        (".github/actionlint.yaml", "{}\n"),
    ]);
    let quiet = shellcheck(&root, "echo '[]'\n");
    let cache = root.join(".git/cache");
    let env = [
        ("RASP_CACHE_DIR", cache.to_str().unwrap()),
        ("RASP_SHELLCHECK", quiet.to_str().unwrap()),
    ];
    let (stdout, stderr) = lint(&root, &env);
    assert!(stdout.contains("no-such-label"), "{stdout}{stderr}");
    let config = root.join(".github/actionlint.yaml");
    std::fs::remove_file(&config).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    let (stdout, stderr) = lint(&root, &env);
    assert!(
        format!("{stdout}{stderr}").contains("could not parse config file"),
        "{stdout}{stderr}"
    );
}

#![cfg(unix)]

#[path = "support/held.rs"]
mod held;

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

fn lint(root: &Path, env: &[(&str, &str)]) -> (String, String) {
    shown(&mut command(root, env))
}

fn command(root: &Path, env: &[(&str, &str)]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "."])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS")
        .envs(env.iter().copied());
    command
}

fn shown(command: &mut Command) -> (String, String) {
    texts(&command.output().unwrap())
}

fn texts(output: &Output) -> (String, String) {
    let Output { stdout, stderr, .. } = output;
    (
        String::from_utf8_lossy(stdout).into_owned(),
        String::from_utf8_lossy(stderr).into_owned(),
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

const SOURCED: [&str; 12] = [
    "lib/a.sh",
    "my lib/a.sh",
    "my a.sh",
    "ab.sh",
    "a&b.sh",
    "lib/a=b.sh",
    "lib.sh",
    "&x",
    "#x",
    "-x",
    ";x",
    "a.sh",
];

#[test]
fn a_script_with_a_changed_sourced_file_is_checked_again() {
    let mut read = 0;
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
        let script = format!("{script}\necho \"$marked\"");
        let workflow = run_steps("bash", &[&script]);
        let mut files = vec![(".github/workflows/a.yml", workflow.as_str())];
        files.extend(SOURCED.map(|name| (name, "marked=1\n")));
        let (_dir, root) = project(&files);
        let cache = root.join(".git/cache");
        let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
        let (before, _) = lint(&root, &env);
        for name in SOURCED {
            std::fs::write(root.join(name), "marked=(a b)\n").unwrap();
        }
        let (cached, _) = lint(&root, &env);
        let (after, _) = lint(&root, &[("RASP_NO_CACHE", "1")]);
        let is_told = |text: &str| text.contains("SC2128");
        assert!(!is_told(&before), "{script}: {before}");
        assert_eq!(is_told(&cached), is_told(&after), "{script}: {cached}");
        read += usize::from(is_told(&after));
    }
    assert!(read > 20, "only {read} scripts read the file");
}

#[test]
fn a_script_that_sources_nothing_is_checked_once() {
    let scripts = [
        "docker build .\nfind . -name x\ndocker build . -t x\necho a. b",
        "cp a . && ls",
    ];
    let (_dir, root) = project(&[(".github/workflows/a.yml", &run_steps("bash", &scripts))]);
    let cache = root.join(".git/cache");
    let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
    drop(lint(&root, &env));
    let points = tempfile::tempdir().unwrap();
    let point = points.path().join("checking scripts");
    std::fs::write(&point, "").unwrap();
    drop(shown(
        command(&root, &env).env("RASP_PAUSE_SAVES", points.path()),
    ));
    assert!(point.exists(), "the scripts were checked again");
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
    let cache = root.join(".git/cache");
    let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
    let output = held::held(&mut command(&root, &env), "checking scripts", || {
        std::fs::write(root.join("act/action.yml"), "[\n").unwrap();
    });
    let (stdout, stderr) = texts(&output);
    assert!(!stdout.contains("could not parse"), "{stdout}{stderr}");
    let (stdout, stderr) = lint(&root, &env);
    assert!(stdout.contains("could not parse"), "{stdout}{stderr}");
}

#[test]
fn a_script_that_cannot_be_followed_does_not_hide_the_others() {
    let deep = format!("{}:{}", "( ".repeat(30_000), " )".repeat(30_000));
    let workflow = run_steps("bash", &["echo $a", &deep, "echo $b"]);
    let (_dir, root) = project(&[(".github/workflows/a.yml", &workflow)]);
    let (stdout, stderr) = lint(&root, &[]);
    assert_eq!(stdout.matches("SC2086").count(), 2, "{stdout}{stderr}");
    assert!(
        stderr.contains("shellcheck could not lint .github/workflows/a.yml")
            && stderr.contains("the script at line 10"),
        "{stdout}{stderr}"
    );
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
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "."])
        .current_dir(&root)
        .env("RASP_CACHE_DIR", root.join(".git/cache"))
        .env("BROKEN", std::ffi::OsString::from_vec(vec![0xff]))
        .env("SHELLCHECK_OPTS", std::ffi::OsString::from_vec(vec![0xff]))
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let (stdout, stderr) = texts(&output);
    assert!(stdout.contains("no-such-label"), "{stdout}{stderr}");
    assert!(
        stderr.contains("could not lint .github/workflows/a.yml: SHELLCHECK_OPTS cannot be used"),
        "{stdout}{stderr}"
    );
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
    let cache = root.join(".git/cache");
    let env = [("RASP_CACHE_DIR", cache.to_str().unwrap())];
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

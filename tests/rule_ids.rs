use std::path::Path;
use std::process::Command;

struct Run {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn rasp(dir: &Path, args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_STEP_SUMMARY")
        .output()
        .unwrap();
    Run {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn check(files: &[(&str, &str)], args: &[&str]) -> Run {
    let dir = project(files);
    let mut all = vec!["check", "--format", "compact"];
    all.extend_from_slice(args);
    rasp(dir.path(), &all)
}

#[test]
fn an_unknown_rule_flag_fails_with_the_closest_id() {
    let run = check(&[("a.py", "x = 1\n")], &["--rule", "trailing-whitespaces"]);
    assert_eq!(run.code, Some(2), "{}{}", run.stdout, run.stderr);
    assert!(
        run.stderr
            .contains("unknown rule `trailing-whitespaces` (did you mean `trailing-whitespace`?)"),
        "{}",
        run.stderr
    );
}

#[test]
fn explain_suggests_the_closest_id() {
    let dir = project(&[]);
    let run = rasp(dir.path(), &["explain", "no-em-dsh"]);
    assert_eq!(run.code, Some(2));
    assert!(
        run.stderr
            .contains("unknown rule `no-em-dsh` (did you mean `no-em-dash`?)"),
        "{}",
        run.stderr
    );
}

#[test]
fn explain_says_where_a_rule_of_an_engine_is_explained() {
    let dir = project(&[]);
    for (id, place) in [
        ("F401", "run `rasp lint --explain F401`"),
        ("ruff/F401", "run `rasp lint --explain F401`"),
        (
            "oxlint/eslint/no-debugger",
            "https://oxc.rs/docs/guide/usage/linter/rules/eslint/no-debugger",
        ),
        (
            "jsx-a11y/alt-text",
            "https://oxc.rs/docs/guide/usage/linter/rules/jsx_a11y/alt-text",
        ),
        (
            "nextjs/no-img-element",
            "https://oxc.rs/docs/guide/usage/linter/rules/nextjs/no-img-element",
        ),
        (
            "oxlint/TS/18007",
            "a finding of oxlint, which `rasp lint` runs",
        ),
        (
            "oxlint/oxlint",
            "a finding of oxlint, which `rasp lint` runs",
        ),
        (
            "ruff/invalid-syntax",
            "a finding of ruff, which `rasp lint` runs",
        ),
        (
            "hadolint/DL3008",
            "a finding of hadolint, which `rasp lint` runs",
        ),
        (
            "typos/recieve",
            "a misspelled word, found by typos, which `rasp spell` runs",
        ),
    ] {
        let run = rasp(dir.path(), &["explain", id]);
        assert_eq!(run.code, Some(2), "{}", run.stdout);
        assert!(run.stderr.contains(place), "{}", run.stderr);
    }
}

#[test]
fn explain_prints_a_rule_of_the_project_itself() {
    let dir = project(&[(
        "rasp.toml",
        "[[custom]]\nid = \"no-legacy\"\npattern = \"legacyFetch\"\nmessage = \"Use the new client\"\nfiles = [\"src/**\"]\n",
    )]);
    for id in ["custom/no-legacy", "no-legacy"] {
        let run = rasp(dir.path(), &["explain", id]);
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        for text in [
            "custom/no-legacy\n",
            "Use the new client",
            "legacyFetch",
            "src/**",
        ] {
            assert!(run.stdout.contains(text), "{text}: {}", run.stdout);
        }
    }
    let run = rasp(dir.path(), &["explain", "custom/no-legcy"]);
    assert_eq!(run.code, Some(2));
}

#[test]
fn lint_explain_says_which_command_knows_the_rule() {
    let dir = project(&[]);
    for (id, place) in [
        ("no-em-dash", "run `rasp explain no-em-dash`"),
        ("hadolint/DL3008", "a finding of hadolint"),
    ] {
        let run = rasp(dir.path(), &["lint", "--explain", id]);
        assert_eq!(run.code, Some(2), "{}", run.stdout);
        assert!(run.stderr.contains(place), "{}", run.stderr);
    }
    let run = rasp(dir.path(), &["lint", "--explain", "ruff/F401"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert!(run.stdout.contains("unused-import"), "{}", run.stdout);
}

#[test]
fn explain_names_a_comment_only_where_one_works() {
    let dir = project(&[]);
    for id in ["max-lines", "secrets"] {
        let run = rasp(dir.path(), &["explain", id]);
        assert!(
            run.stdout.contains(&format!(
                "Suppress one line with a `rasp-ignore {id}` comment."
            )),
            "{}",
            run.stdout
        );
    }
    for id in ["max-file-size", "lockfile-conflict"] {
        let run = rasp(dir.path(), &["explain", id]);
        assert!(
            run.stdout.contains("A comment cannot suppress this rule."),
            "{}",
            run.stdout
        );
        assert!(!run.stdout.contains("rasp-ignore"), "{}", run.stdout);
    }
}

#[test]
fn an_unknown_id_in_rules_fails_loudly() {
    let run = check(
        &[
            ("a.py", "x = 1\n"),
            ("rasp.toml", "[rules]\ntrailing-whitespaces = \"error\"\n"),
        ],
        &[],
    );
    assert_eq!(run.code, Some(2), "{}{}", run.stdout, run.stderr);
    assert!(
        run.stderr.contains(
            "unknown rule `trailing-whitespaces` in [rules] (did you mean `trailing-whitespace`?)"
        ),
        "{}",
        run.stderr
    );
}

#[test]
fn an_unknown_id_in_overrides_fails_loudly() {
    let run = check(
        &[
            ("a.py", "x = 1\n"),
            (
                "rasp.toml",
                "[[overrides]]\nfiles = [\"*.py\"]\nrules = { no-em-dsh = \"off\" }\n",
            ),
        ],
        &[],
    );
    assert_eq!(run.code, Some(2), "{}{}", run.stdout, run.stderr);
    assert!(
        run.stderr
            .contains("unknown rule `no-em-dsh` in [[overrides]] rules"),
        "{}",
        run.stderr
    );
}

#[test]
fn engine_ids_custom_ids_and_tool_families_are_accepted() {
    let run = check(
        &[
            ("a.py", "import lodash\n"),
            (
                "rasp.toml",
                "[rules]\nshellcheck = \"off\"\n\"shellcheck/SC2086\" = \"warn\"\ntypos = \"warn\"\nlodash = \"warn\"\n\n[[custom]]\nid = \"lodash\"\npattern = \"lodash\"\nmessage = \"no lodash\"\n",
            ),
        ],
        &["--rule", "lodash", "--rule", "shellcheck/SC2086"],
    );
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(
        run.stdout.lines().next(),
        Some("a.py:1:8: warning [custom/lodash] no lodash")
    );
}

#[test]
fn rule_flag_runs_a_rule_the_preset_turns_off_at_its_strict_level() {
    let files = [("a.py", "x = \u{201c}hi\u{201d}\n")];
    let all = check(&files, &[]);
    assert!(!all.stdout.contains("no-smart-quotes"), "{}", all.stdout);
    let only = check(&files, &["--rule", "no-smart-quotes"]);
    assert_eq!(only.code, Some(0), "{}{}", only.stdout, only.stderr);
    let lines: Vec<&str> = only.stdout.lines().collect();
    assert_eq!(
        lines[..2],
        [
            "a.py:1:5: warning [no-smart-quotes] curly quote in code",
            "a.py:1:8: warning [no-smart-quotes] curly quote in code",
        ],
        "{}",
        only.stdout
    );
    assert!(
        lines[2].starts_with("0 errors, 2 warnings, 1 file, "),
        "{}",
        only.stdout
    );
}

#[test]
fn a_custom_rule_without_files_skips_its_own_definition() {
    let run = check(
        &[
            ("a.py", "import lodash\n"),
            (
                "rasp.toml",
                "[[custom]]\nid = \"lodash\"\npattern = \"lodash\"\nmessage = \"no lodash\"\n",
            ),
        ],
        &[],
    );
    let found: Vec<&str> = run
        .stdout
        .lines()
        .filter(|line| line.contains("custom/lodash"))
        .collect();
    assert_eq!(
        found,
        ["a.py:1:8: error [custom/lodash] no lodash"],
        "{}",
        run.stdout
    );
}

#[test]
fn the_compact_count_line_uses_singulars() {
    let run = check(&[("a.py", "x = 1   \n")], &[]);
    let last = run.stdout.lines().last().unwrap();
    assert!(last.starts_with("0 errors, 1 warning, 1 file, "), "{last}");
}

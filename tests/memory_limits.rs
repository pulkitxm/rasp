#![cfg(target_os = "linux")]

use std::path::Path;
use std::process::Command;

const STEP: u64 = 8 << 10;
const MOST_STEPS: u64 = 400;

fn under_a_limit(
    root: &Path,
    cache: &Path,
    limit: Option<u64>,
    args: &str,
) -> (Option<i32>, String) {
    let limit = limit.map_or_else(String::new, |limit| format!("ulimit -v {limit} && "));
    let output = Command::new("sh")
        .arg("-c")
        .arg(format!(r#"{limit}exec "$0" {args}"#))
        .arg(env!("CARGO_BIN_EXE_rasp"))
        .env("XDG_CACHE_HOME", cache)
        .env_remove("MALLOC_ARENA_MAX")
        .env_remove("MIMALLOC_ARENA_RESERVE")
        .current_dir(root)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), text)
}

fn write(root: &Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

#[test]
fn what_a_smaller_stack_could_not_check_is_never_passed_or_cached() {
    let project = tempfile::tempdir().unwrap();
    let deep = format!(
        "const deep = {}{};\nconst t2 = t(\"used\");\n// \"lonely\"\n",
        "[".repeat(8000),
        "]".repeat(8000)
    );
    write(
        project.path(),
        &[
            (
                "locales/en.json",
                "{\"used\":\"Used\",\"lonely\":\"Lonely\"}\n",
            ),
            (
                "locales/fr.json",
                "{\"used\":\"Utilise\",\"lonely\":\"Seul\"}\n",
            ),
            (
                "package.json",
                "{\"name\":\"t\",\"dependencies\":{\"i18next\":\"1.0.0\"}}\n",
            ),
            ("rasp.toml", "[i18n.rules]\nunused-key = \"error\"\n"),
            ("src/a.ts", &deep),
        ],
    );
    let mut refused_under_a_limit = false;
    for step in 1..MOST_STEPS {
        let cache = tempfile::tempdir().unwrap();
        let limit = step * STEP;
        let (code, limited) =
            under_a_limit(project.path(), cache.path(), Some(limit), "i18n check");
        assert_ne!(code, Some(0), "ulimit -v {limit}: {limited}");
        let (code, after) = under_a_limit(project.path(), cache.path(), None, "i18n check");
        assert_eq!(code, Some(1), "after ulimit -v {limit}: {after}\n{limited}");
        assert!(
            after.contains("is not used"),
            "after ulimit -v {limit}: {after}"
        );
        refused_under_a_limit |= limited.contains("under this memory limit");
        if limited.contains("is not used") {
            assert!(refused_under_a_limit, "no limit lowered the nesting limit");
            return;
        }
    }
    panic!("no limit was enough");
}

#[test]
fn once_an_address_space_is_enough_every_larger_one_is_too() {
    let project = tempfile::tempdir().unwrap();
    write(
        project.path(),
        &[("a.js", "const a = 1;\n"), ("a.json", "{ \"a\": 1 }\n")],
    );
    let cache = tempfile::tempdir().unwrap();
    for command in ["fmt --check --no-cache", "lint"] {
        let run = |step| {
            let limit = step * STEP;
            let (code, text) = under_a_limit(project.path(), cache.path(), Some(limit), command);
            (limit, code, text)
        };
        let first = (1..MOST_STEPS)
            .find(|step| run(*step).1 == Some(0))
            .unwrap_or_else(|| panic!("{command}: no limit was enough"));
        for step in first + 8..first + 100 {
            let (limit, code, text) = run(step);
            assert_eq!(code, Some(0), "{command} with ulimit -v {limit}: {text}");
        }
    }
}

#[test]
fn a_module_left_out_of_formatting_stays_left_out_under_every_limit() {
    const LEFT_OUT: &str = "fn  b( ) { }\n";
    const FORMATTED: &str = "fn c() {\n    let c = (1);\n}\n";
    let project = tempfile::tempdir().unwrap();
    let deep = format!(
        "fn c() {{ let c = {}1{}; }}\n",
        "(".repeat(600),
        ")".repeat(600)
    );
    write(
        project.path(),
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            ),
            ("src/main.rs", "#[rustfmt::skip]\nmod b;\n\nfn main() {}\n"),
            ("src/b.rs", LEFT_OUT),
            ("src/bin/c.rs", &deep),
        ],
    );
    let cache = tempfile::tempdir().unwrap();
    let mut passed = 0;
    for step in (1..100).step_by(3) {
        let limit = step * STEP;
        let (code, text) = under_a_limit(project.path(), cache.path(), Some(limit), "fmt");
        let left_out = std::fs::read_to_string(project.path().join("src/b.rs")).unwrap();
        assert_eq!(left_out, LEFT_OUT, "ulimit -v {limit}: {text}");
        let formatted = std::fs::read_to_string(project.path().join("src/bin/c.rs")).unwrap();
        let says_so = text.contains("formatted src/bin/c.rs");
        let expected = if says_so { FORMATTED } else { &deep };
        assert_eq!(formatted, expected, "ulimit -v {limit}: {text}");
        if code == Some(0) {
            assert!(says_so, "ulimit -v {limit}: {text}");
            passed += 1;
        } else {
            let names_the_other = text.contains("failed src/main.rs");
            assert!(!says_so || names_the_other, "ulimit -v {limit}: {text}");
        }
        std::fs::write(project.path().join("src/bin/c.rs"), &deep).unwrap();
    }
    assert!(passed > 0, "no limit was enough");
}

#[test]
fn a_nested_shell_script_is_formatted_under_a_limit_and_a_deeper_one_is_named() {
    const LIMIT: u64 = 1_500_000;
    let project = tempfile::tempdir().unwrap();
    let nested =
        |levels: usize| format!("{}a  b{}\n", "f() { ".repeat(levels), "; }".repeat(levels));
    let (nested, deep) = (nested(45), nested(3000));
    write(
        project.path(),
        &[("nested.sh", nested.as_str()), ("deep.sh", deep.as_str())],
    );
    let cache = tempfile::tempdir().unwrap();
    let read = |name| std::fs::read_to_string(project.path().join(name)).unwrap();
    let (code, text) = under_a_limit(project.path(), cache.path(), Some(LIMIT), "fmt");
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("deep.sh:1:1877: nesting is deeper than 625 levels under this memory limit"),
        "{text}"
    );
    assert_eq!(read("nested.sh"), nested.replace("  ", " "));
    assert_eq!(read("deep.sh"), deep);
    let (code, text) = under_a_limit(project.path(), cache.path(), None, "fmt");
    assert_eq!(code, Some(0), "{text}");
    assert_eq!(read("deep.sh"), deep.replace("  ", " "));
}

#[test]
fn a_nested_shell_script_does_not_lower_the_limits_of_other_files() {
    const LIMITS: std::ops::Range<u64> = 45..70;
    const SPREAD_BETWEEN_RUNS: u64 = 2_000;
    let script = format!("echo {}a{}\n", "$( ".repeat(150), " )".repeat(150));
    let data = format!("{}1{}\n", "[".repeat(700), "]".repeat(700));
    let alone = tempfile::tempdir().unwrap();
    write(alone.path(), &[("b.json", data.as_str())]);
    let both = tempfile::tempdir().unwrap();
    write(
        both.path(),
        &[("a.sh", script.as_str()), ("b.json", data.as_str())],
    );
    let cache = tempfile::tempdir().unwrap();
    let command = "fmt --check --no-cache";
    let is_lowered = |text: &str| {
        text.lines()
            .any(|line| line.contains("b.json") && line.contains("under this memory limit"))
    };
    let mut compared = 0;
    for step in LIMITS {
        let limit = Some(step * 10_000);
        let less = Some(step * 10_000 - SPREAD_BETWEEN_RUNS);
        let (code, _) = under_a_limit(alone.path(), cache.path(), less, command);
        if code != Some(1) {
            continue;
        }
        let (code, text) = under_a_limit(alone.path(), cache.path(), limit, command);
        assert_eq!(code, Some(1), "{limit:?}: {text}");
        assert!(!is_lowered(&text), "{limit:?}: {text}");
        let (_, text) = under_a_limit(both.path(), cache.path(), limit, command);
        assert!(!is_lowered(&text), "{limit:?}: {text}");
        compared += 1;
    }
    assert!(compared > 0, "no limit was enough");
}

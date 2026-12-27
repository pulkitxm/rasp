use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

type Key = (String, u64, u64, String);

const DEFAULT_CHECKS: &str = "clang-diagnostic-*,bugprone-*,-bugprone-easily-swappable-parameters";
const ANALYZER_CHECKS: &str = "clang-diagnostic-*,clang-analyzer-*,bugprone-*";

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_CLANG_TIDY") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_CLANG_TIDY must point at the official clang-tidy binary in CI"
    );
    None
}

const FILES: &[(&str, &str)] = &[
    (
        "src/null.c",
        "#include <stddef.h>\n\nint first(int *p) {\n  if (p == NULL) {\n    return *p;\n  }\n  return 0;\n}\n\nint pick(int a) {\n  if (a) {\n    return 1;\n  } else {\n    return 1;\n  }\n}\n\nint missing(int a) {\n  if (a) {\n    return 1;\n  }\n}\n",
    ),
    (
        "src/flag.c",
        "#ifdef FEATURE\nint garbage(void) {\n  int x;\n  return x;\n}\n\nint partial(int a) {\n  if (a) {\n    return 1;\n  }\n}\n#endif\nint keep(void) { return 1; }\n",
    ),
    (
        "src/copy.cpp",
        "#include <cstring>\n\nvoid copy(char *dst, const char *src) {\n  char buf[4];\n  std::strcpy(buf, src);\n  int n = sizeof(buf) / sizeof(char *);\n  (void)n;\n  dst[0] = buf[0];\n}\n",
    ),
];

fn project(database: bool) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in FILES {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    if database {
        let entries: Vec<serde_json::Value> = FILES
            .iter()
            .map(|(rel, _)| {
                let compiler = if Path::new(rel)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("cpp"))
                {
                    "clang++"
                } else {
                    "clang"
                };
                serde_json::json!({
                    "directory": root.to_string_lossy(),
                    "file": rel,
                    "arguments": [compiler, "-DFEATURE", "-c", rel],
                })
            })
            .collect();
        std::fs::create_dir_all(root.join("build")).unwrap();
        std::fs::write(
            root.join("build/compile_commands.json"),
            serde_json::to_string(&entries).unwrap(),
        )
        .unwrap();
    }
    (dir, root)
}

fn tidy_findings(tidy: &Path, root: &Path, database: bool, checks: &str) -> BTreeSet<Key> {
    let files: Vec<&str> = FILES.iter().map(|(rel, _)| *rel).collect();
    tidy_findings_in(tidy, root, database, checks, &files)
}

fn tidy_findings_in(
    tidy: &Path,
    root: &Path,
    database: bool,
    checks: &str,
    files: &[&str],
) -> BTreeSet<Key> {
    let mut command = Command::new(tidy);
    _ = command.args(["--quiet", &format!("--checks={checks}")]);
    if database {
        _ = command.arg("-p").arg(root.join("build"));
    }
    _ = command.args(files);
    if !database {
        _ = command.arg("--");
        if cfg!(target_os = "macos") {
            let sdk = Command::new("xcrun")
                .arg("--show-sdk-path")
                .output()
                .unwrap();
            _ = command
                .arg("-isysroot")
                .arg(String::from_utf8_lossy(&sdk.stdout).trim());
        }
    }
    let output = command.current_dir(root).output().unwrap();
    parse_tidy(root, &output.stdout)
}

fn parse_tidy(root: &Path, stdout: &[u8]) -> BTreeSet<Key> {
    let pattern =
        regex::Regex::new(r"^(.+?):(\d+):(\d+): (?:warning|error): .* \[([^\]]+)\]$").unwrap();
    String::from_utf8_lossy(stdout)
        .lines()
        .filter_map(|line| pattern.captures(line))
        .map(|caps| {
            let path = root.join(&caps[1]);
            let rel = dunce::simplified(&path)
                .strip_prefix(dunce::simplified(root))
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            (
                rel,
                caps[2].parse().unwrap(),
                caps[3].parse().unwrap(),
                format!("clang-tidy/{}", &caps[4]),
            )
        })
        .collect()
}

fn rasp_findings(root: &Path) -> BTreeSet<Key> {
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env_remove("RASP_CLANG_TIDY")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["rule"].as_str().unwrap().starts_with("clang-tidy/"))
        .map(|d| {
            (
                d["path"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["rule"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn lint_matches_clang_tidy_with_a_compile_database() {
    let Some(tidy) = official() else {
        return;
    };
    let (_dir, root) = project(true);
    let want = tidy_findings(&tidy, &root, true, DEFAULT_CHECKS);
    assert!(
        want.iter().any(|(path, ..)| path == "src/flag.c"),
        "the database defines FEATURE: {want:?}"
    );
    assert!(want.len() >= 3, "{want:?}");
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn lint_matches_clang_tidy_when_the_analyzer_is_opted_in() {
    let Some(tidy) = official() else {
        return;
    };
    let (_dir, root) = project(true);
    std::fs::write(
        root.join("rasp.toml"),
        format!("[lint.cpp]\nchecks = \"{ANALYZER_CHECKS}\"\n"),
    )
    .unwrap();
    let want = tidy_findings(&tidy, &root, true, ANALYZER_CHECKS);
    assert!(
        want.iter()
            .any(|(.., rule)| rule.starts_with("clang-tidy/clang-analyzer-")),
        "the analyzer reports the uninitialized return: {want:?}"
    );
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn lint_matches_clang_tidy_without_a_compile_database() {
    let Some(tidy) = official() else {
        return;
    };
    let (_dir, root) = project(false);
    let want = tidy_findings(&tidy, &root, false, DEFAULT_CHECKS);
    assert!(
        !want.iter().any(|(path, ..)| path == "src/flag.c"),
        "FEATURE is undefined: {want:?}"
    );
    assert!(!want.is_empty(), "{want:?}");
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn a_config_with_the_removed_temporary_dtors_key_still_applies() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join(".clang-tidy"),
        "---\nChecks: '-*,bugprone-sizeof-expression'\nAnalyzeTemporaryDtors: false\nCheckOptions:\n  - key: bugprone-sizeof-expression.WarnOnSizeOfPointer\n    value: true\n...\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/size.c"),
        "int size(int *p) {\n  int unused = 1 / 2;\n  return sizeof(p);\n}\n",
    )
    .unwrap();
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        assert_eq!(value["summary"]["complete"], true, "{value}");
        let found: Vec<(u64, &str)> = value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| (d["line"].as_u64().unwrap(), d["rule"].as_str().unwrap()))
            .collect();
        assert_eq!(
            found,
            [(3, "clang-tidy/bugprone-sizeof-expression")],
            "{value}"
        );
    }
}

#[test]
fn clang_tidy_file_replaces_the_default_checks() {
    let Some(tidy) = official() else {
        return;
    };
    let (_dir, root) = project(true);
    std::fs::write(
        root.join(".clang-tidy"),
        "Checks: '-*,bugprone-sizeof-expression'\n",
    )
    .unwrap();
    let output = Command::new(&tidy)
        .args(["--quiet", "-p"])
        .arg(root.join("build"))
        .args(FILES.iter().map(|(rel, _)| *rel))
        .current_dir(&root)
        .output()
        .unwrap();
    let want = parse_tidy(&root, &output.stdout);
    let checks: BTreeSet<&str> = want
        .iter()
        .map(|(_, _, _, rule)| rule.as_str())
        .filter(|rule| *rule != "clang-tidy/clang-diagnostic-error")
        .collect();
    assert_eq!(
        checks,
        BTreeSet::from(["clang-tidy/bugprone-sizeof-expression"]),
        "{want:?}"
    );
    assert_eq!(rasp_findings(&root), want);
}

fn alias_project(rules: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let files = [
        ("a.c", "int scale(int x) { return x * 1234; }\n"),
        (
            ".clang-tidy",
            "Checks: '-*,readability-magic-numbers,cppcoreguidelines-avoid-magic-numbers'\nWarningsAsErrors: '*'\n",
        ),
        ("rasp.toml", rules),
    ];
    for (rel, text) in files {
        std::fs::write(root.join(rel), text).unwrap();
    }
    (dir, root)
}

#[test]
fn warnings_as_errors_and_aliases_keep_the_check_name() {
    let Some(tidy) = official() else {
        return;
    };
    let reported = |rules: &str| -> Vec<(String, String)> {
        let (_dir, root) = alias_project(rules);
        lint_json(&root, &tidy, false)["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                (
                    d["rule"].as_str().unwrap().to_owned(),
                    d["severity"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    let found = |rule: &str, severity: &str| vec![(rule.to_owned(), severity.to_owned())];
    assert_eq!(
        reported(""),
        found("clang-tidy/cppcoreguidelines-avoid-magic-numbers", "error")
    );
    assert_eq!(
        reported("[rules]\n\"clang-tidy/readability-magic-numbers\" = \"warn\"\n"),
        found("clang-tidy/readability-magic-numbers", "warn")
    );
    for rule in [
        "readability-magic-numbers",
        "cppcoreguidelines-avoid-magic-numbers",
    ] {
        assert_eq!(
            reported(&format!("[rules]\n\"clang-tidy/{rule}\" = \"off\"\n")),
            []
        );
    }
}

#[test]
fn every_chunk_of_a_large_project_is_reported() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    let files: Vec<String> = (0..150).map(|n| format!("src/unit{n:03}.c")).collect();
    for (n, rel) in files.iter().enumerate() {
        std::fs::write(
            root.join(rel),
            format!(
                "int unit{n}(int *p) {{\n{}  return sizeof(p) / sizeof(int *);\n}}\n",
                "\n".repeat(n % 7)
            ),
        )
        .unwrap();
    }
    let output = Command::new(&tidy)
        .args(["--quiet", &format!("--checks={DEFAULT_CHECKS}")])
        .args(&files)
        .arg("--")
        .current_dir(&root)
        .output()
        .unwrap();
    let want = parse_tidy(&root, &output.stdout);
    assert_eq!(
        want.iter()
            .map(|(path, ..)| path.as_str())
            .collect::<BTreeSet<_>>()
            .len(),
        files.len(),
        "{want:?}"
    );
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn headers_missing_without_a_compile_database_get_one_hint() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for name in ["a.c", "b.c"] {
        std::fs::write(root.join(name), "#include \"size.h\"\n").unwrap();
    }
    let stderr = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("lint")
            .current_dir(&root)
            .env("RASP_CLANG_TIDY", &tidy)
            .env("RASP_NO_CACHE", "1")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        String::from_utf8(output.stderr).unwrap()
    };
    let away = tempfile::tempdir().unwrap();
    std::fs::write(away.path().join("size.h"), "int size(void);\n").unwrap();
    let hint = "warning: clang-tidy could not find headers included in 2 files, because there is no compile_commands.json";
    assert_eq!(stderr().matches(hint).count(), 1, "{}", stderr());
    let commands: Vec<serde_json::Value> = ["a.c", "b.c"]
        .iter()
        .map(|name| {
            serde_json::json!({
                "directory": root,
                "file": name,
                "arguments": ["clang", "-I", away.path(), "-c", name],
            })
        })
        .collect();
    std::fs::write(
        root.join("compile_commands.json"),
        serde_json::to_string(&commands).unwrap(),
    )
    .unwrap();
    assert!(!stderr().contains("compile_commands.json"), "{}", stderr());
}

#[test]
fn clang_tidy_and_oxlint_both_report_in_one_run() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    for n in 0..10 {
        std::fs::write(
            root.join(format!("src/unit{n}.c")),
            format!("int unit{n}(int *p) {{ return sizeof(p) / sizeof(int *); }}\n"),
        )
        .unwrap();
    }
    std::fs::write(root.join("src/app.js"), "var x = 1;\ndebugger;\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(&root)
        .env("RASP_CLANG_TIDY", &tidy)
        .env("RASP_NO_CACHE", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let engines: BTreeSet<&str> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["rule"].as_str()?.split('/').next())
        .collect();
    assert!(
        engines.contains("clang-tidy") && engines.contains("oxlint"),
        "{engines:?} {stderr}"
    );
}

fn lint_json(root: &Path, tidy: &Path, cached: bool) -> serde_json::Value {
    lint_json_with(root, tidy, cached, &root.join(".rasp-test-cache"))
}

fn lint_json_with(root: &Path, tidy: &Path, cached: bool, cache: &Path) -> serde_json::Value {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(["lint", "--output-format", "json", "."])
        .current_dir(root)
        .env("RASP_CLANG_TIDY", tidy)
        .env("RASP_CACHE_DIR", cache)
        .env_remove("RASP_NO_CACHE")
        .env_remove("GITHUB_ACTIONS");
    if !cached {
        _ = command.env("RASP_NO_CACHE", "1");
    }
    let output = command.output().unwrap();
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "rasp lint printed invalid JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn a_header_finding_shared_by_several_files_is_reported_once_cold_warm_and_uncached() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let write = |rel: &str, text: &str| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let header = "#pragma once\ninline int size(int *p) { return sizeof(p) / sizeof(int *); }\n";
    write("src/size.hpp", header);
    write(
        ".clang-tidy",
        "Checks: '-*,bugprone-sizeof-expression'\nHeaderFilterRegex: '.*\\.hpp'\n",
    );
    let sources: Vec<String> = (0..6).map(|n| format!("src/u{n}.cpp")).collect();
    for (n, rel) in sources.iter().enumerate() {
        write(
            rel,
            &format!("#include \"size.hpp\"\nint u{n}(int *p) {{ return size(p); }}\n"),
        );
    }
    let official = Command::new(&tidy)
        .arg("--quiet")
        .args(&sources)
        .arg("--")
        .current_dir(&root)
        .output()
        .unwrap();
    let want: Vec<Key> = parse_tidy(&root, &official.stdout).into_iter().collect();
    assert_eq!(want.len(), 1, "{want:?}");
    let findings = |cached: bool| -> Vec<Key> {
        lint_json(&root, &tidy, cached)["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                (
                    d["path"].as_str().unwrap().to_owned(),
                    d["line"].as_u64().unwrap(),
                    d["column"].as_u64().unwrap(),
                    d["rule"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    for cached in [true, true, false] {
        assert_eq!(findings(cached), want, "cached {cached}");
    }
    write("src/size.hpp", &header.replace("/ sizeof(int *)", "/ 2"));
    for cached in [true, false] {
        assert_eq!(findings(cached), [], "cached {cached}");
    }
}

#[test]
fn findings_are_read_when_the_config_asks_for_colours() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join(".clang-tidy"),
        "UseColor: true\nChecks: '-*,bugprone-sizeof-expression'\n",
    )
    .unwrap();
    std::fs::write(
        root.join("size.c"),
        "int size(int *p) { return sizeof(p) / sizeof(int *); }\n",
    )
    .unwrap();
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        let found = value["diagnostics"].as_array().unwrap();
        assert_eq!(found.len(), 1, "{value}");
        assert_eq!(found[0]["rule"], "clang-tidy/bugprone-sizeof-expression");
    }
}

#[test]
fn a_file_clang_tidy_cannot_process_keeps_the_other_files_findings() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("src/ok.c"),
        "int size(int *p) {\n  return sizeof(p) / sizeof(int *);\n}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/table.c"),
        "static const int table[] = {1, 2, 3};\n",
    )
    .unwrap();
    std::fs::write(
        root.join("src/table.inl"),
        "static const int table[] = {1, 2, 3};\n",
    )
    .unwrap();
    let commands = serde_json::json!([
        {"directory": root, "file": "src/ok.c", "arguments": ["clang", "-c", "src/ok.c"]},
        {"directory": root, "file": "src/table.c", "arguments": ["clang", "-c"]},
    ]);
    std::fs::write(root.join("compile_commands.json"), commands.to_string()).unwrap();
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        let rules: Vec<(&str, &str)> = value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| (d["path"].as_str().unwrap(), d["rule"].as_str().unwrap()))
            .collect();
        assert_eq!(
            rules,
            [("src/ok.c", "clang-tidy/bugprone-sizeof-expression")],
            "cached {cached}: {value}"
        );
        assert_eq!(value["summary"]["complete"], false, "{value}");
        let failed = value["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{value}");
        assert!(
            failed[0]["message"]
                .as_str()
                .unwrap()
                .starts_with("clang-tidy could not lint src/table.c: "),
            "{value}"
        );
    }
}

#[test]
fn a_part_that_no_file_includes_is_named_and_a_fragment_is_not() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join("ok.c"),
        "int size(int *p) {\n  return sizeof(p) / sizeof(int *);\n}\n",
    )
    .unwrap();
    for name in ["values.inl", "values.h++"] {
        std::fs::write(root.join(name), "{1, 2},\n{3, 4},\n").unwrap();
    }
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        let found = value["diagnostics"].as_array().unwrap();
        assert_eq!(found.len(), 1, "{value}");
        assert_eq!(found[0]["path"], "ok.c", "{value}");
        let skipped = skipped_files(&value);
        assert_eq!(skipped.len(), 1, "{value}");
        assert!(
            skipped[0].0 == "values.h++"
                && skipped[0].1.starts_with(
                    "does not compile without the file that includes it, and no source file here does (values.h++:1: "
                ),
            "{value}"
        );
    }
}

#[test]
fn headers_are_linted_in_the_language_of_their_project() {
    let Some(tidy) = official() else {
        return;
    };
    let size = "  int size(int *p) { return sizeof(p) / sizeof(int *); }\n";
    let class = format!("namespace demo {{\nclass Vec {{\n{size}}};\n}} // namespace demo\n");
    let shared = "#ifdef __cplusplus\nextern \"C\" {\n#endif\nstatic inline int size(int *new) { return sizeof(new) / sizeof(int *); }\n#ifdef __cplusplus\n}\n#endif\n";
    let twin =
        "#pragma once\nstatic inline bool same(int *p) { return sizeof(p) / sizeof(int *); }\n";
    let files = [
        ("vec.h", class.as_str(), 3),
        ("vec.h++", &class, 3),
        ("shared.h", shared, 4),
        ("twin.h", twin, 2),
    ];
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text, _) in files {
        std::fs::write(root.join(rel), text).unwrap();
    }
    std::fs::write(root.join("twin.cc"), "#include \"twin.h\"\n").unwrap();
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        assert_eq!(value["summary"]["complete"], true, "{value}");
        let want: BTreeSet<(&str, u64, &str)> = files
            .iter()
            .map(|(rel, _, line)| (*rel, *line, "clang-tidy/bugprone-sizeof-expression"))
            .collect();
        assert_eq!(found_lines(&value), want, "cached {cached}: {value}");
    }
}

fn found_lines(value: &serde_json::Value) -> BTreeSet<(&str, u64, &str)> {
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["path"].as_str().unwrap(),
                d["line"].as_u64().unwrap(),
                d["rule"].as_str().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_cpp_header_keeps_its_findings_when_warnings_are_errors() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join(".clang-tidy"),
        "WarningsAsErrors: '*'\nChecks: 'clang-diagnostic-*,bugprone-*'\n",
    )
    .unwrap();
    std::fs::write(
        root.join("vec.h"),
        "namespace demo {\ninline int size(int *p) { return sizeof(p) / sizeof(int *); }\n}\n",
    )
    .unwrap();
    let value = lint_json(&root, &tidy, false);
    assert_eq!(
        found_lines(&value),
        [("vec.h", 2, "clang-tidy/bugprone-sizeof-expression")].into(),
        "{value}"
    );
}

#[test]
fn flags_that_c_does_not_allow_make_every_header_cpp() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join(".clang-tidy"),
        "ExtraArgs: ['-std=c++20']\nChecks: 'clang-diagnostic-*,bugprone-*'\n",
    )
    .unwrap();
    std::fs::write(
        root.join("vec.h"),
        "struct Vec {\n  int size(int *p) { return sizeof(p) / sizeof(int *); }\n};\n",
    )
    .unwrap();
    std::fs::write(root.join("plain.h"), "namespace demo {\nint size();\n}\n").unwrap();
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        assert_eq!(value["summary"]["complete"], true, "{value}");
        assert_eq!(
            found_lines(&value),
            [("vec.h", 2, "clang-tidy/bugprone-sizeof-expression")].into(),
            "cached {cached}: {value}"
        );
    }
}

#[test]
fn flags_that_c_does_not_allow_count_beside_other_findings() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join(".clang-tidy"),
        "ExtraArgs: ['-std=c++20']\nChecks: 'clang-diagnostic-*,bugprone-*'\n",
    )
    .unwrap();
    std::fs::write(
        root.join("api.h"),
        "#pragma once\n#ifdef __cplusplus\n#include <cstddef>\nextern \"C\" {\n#endif\nint f(int v);\n#ifdef __cplusplus\n}\n#endif\nnamespace demo {}\n",
    )
    .unwrap();
    let value = lint_json(&root, &tidy, false);
    assert_eq!(value["summary"]["complete"], true, "{value}");
    assert_eq!(found_lines(&value), BTreeSet::new(), "{value}");
}

#[test]
fn flags_that_cpp_does_not_allow_keep_the_c_reading() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join(".clang-tidy"),
        "ExtraArgs: ['-std=c11']\nChecks: '-*,bugprone-*'\n",
    )
    .unwrap();
    for (rel, text) in [
        (
            "vec.h",
            "#pragma once\n#include <vector>\nnamespace demo {\nint f(std::vector<int> v);\n}\n",
        ),
        ("space.h", "#pragma once\nnamespace demo {}\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let value = lint_json(&root, &tidy, false);
    assert_eq!(value["summary"]["complete"], true, "{value}");
    let mut want = tidy_findings_in(&tidy, &root, false, "-*,bugprone-*", &["space.h"]);
    want.extend(tidy_findings_in(
        &tidy,
        &root,
        false,
        "-*,bugprone-*",
        &["vec.h"],
    ));
    assert!(want.iter().any(|(path, ..)| path == "space.h"), "{want:?}");
    assert_eq!(by_file_name(&value), names_of(&want), "{value}");
}

#[test]
fn a_header_read_twice_notices_what_appears_and_changes_around_it() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let write = |rel: &str, text: &str| std::fs::write(root.join(rel), text).unwrap();
    std::fs::create_dir_all(root.join("parts")).unwrap();
    write(
        "vec.h",
        "#pragma once\n#include <cstddef>\n#include \"parts/dep.h\"\nnamespace demo {}\n",
    );
    let check = |step: &str, want: &[(&str, u64)]| {
        for cached in [true, true, false] {
            let value = lint_json(&root, &tidy, cached);
            assert_eq!(
                compile_errors(&value),
                want.iter().copied().collect(),
                "{step}, cached {cached}: {value}"
            );
        }
    };
    check("the include is missing", &[("vec.h", 3)]);
    write("parts/dep.h", "#pragma once\nnamespace part {}\n");
    check("the include appears", &[]);
    write("parts/dep.h", "#pragma once\nnamespace part { broken }\n");
    check("the include breaks", &[("parts/dep.h", 2)]);
    write("parts/dep.h", "#pragma once\nnamespace part {}\n");
    check("the include is mended", &[]);
    write("vec.c", "int one(void) { return 1; }\n");
    check("a C file of the same name appears", &[]);
    write("vec.c", "#include \"vec.h\"\n");
    let as_c = tidy_findings_in(&tidy, &root, false, DEFAULT_CHECKS, &["vec.c"]);
    assert!(!as_c.is_empty());
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        assert_eq!(
            by_file_name(&value),
            names_of(&as_c),
            "a C file includes it, cached {cached}: {value}"
        );
    }
    std::fs::remove_file(root.join("vec.c")).unwrap();
    check("the C file is gone", &[]);
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

fn by_file_name(value: &serde_json::Value) -> BTreeSet<(&str, u64, &str)> {
    found_lines(value)
        .into_iter()
        .map(|(path, line, rule)| (file_name(path), line, rule))
        .collect()
}

fn names_of(findings: &BTreeSet<Key>) -> BTreeSet<(&str, u64, &str)> {
    findings
        .iter()
        .map(|(path, line, _, rule)| (file_name(path), *line, rule.as_str()))
        .collect()
}

fn compile_errors(value: &serde_json::Value) -> BTreeSet<(&str, u64)> {
    found_lines(value)
        .into_iter()
        .filter(|(_, _, rule)| *rule == "clang-tidy/clang-diagnostic-error")
        .map(|(path, line, _)| (path, line))
        .collect()
}

fn project_with_library(dir: &Path, library: &str, header: &str) -> PathBuf {
    let root = dir.join("project");
    let include = dir.join("library");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&include).unwrap();
    std::fs::write(include.join("library"), library).unwrap();
    std::fs::write(
        root.join(".clang-tidy"),
        format!(
            "ExtraArgs: ['-isystem{}']\nChecks: 'clang-diagnostic-*,bugprone-*'\n",
            include.display().to_string().replace('\\', "/")
        ),
    )
    .unwrap();
    std::fs::write(root.join("vec.h"), header).unwrap();
    root.canonicalize().unwrap()
}

#[test]
fn a_library_that_only_cpp_can_read_makes_its_header_cpp() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = project_with_library(
        dir.path(),
        "#pragma once\n#ifndef __cplusplus\n#error only for C++\n#endif\nnamespace library {}\n",
        "#pragma once\n#include <library>\nnamespace demo { broken }\n",
    );
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        assert_eq!(value["summary"]["complete"], true, "{value}");
        assert_eq!(
            compile_errors(&value),
            [("vec.h", 3)].into(),
            "cached {cached}: {value}"
        );
    }
}

#[test]
fn a_c_library_that_needs_another_include_keeps_its_header_c() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = project_with_library(
        dir.path(),
        "#pragma once\n#ifndef HAVE_BOOL\nbool ready(void);\n#endif\n",
        "#pragma once\n#include <library>\nstruct opts { int explicit; int virtual; };\nstruct pt { int x; };\nstatic inline int use(const struct pt *p) { return p->x; }\nstatic inline int go(void) { return use(&(struct pt){1}); }\n",
    );
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        let found = compile_errors(&value);
        assert!(
            found.len() == 1
                && found
                    .iter()
                    .all(|(path, line)| path.ends_with("/library/library") && *line == 3),
            "cached {cached}: {value}"
        );
    }
}

#[test]
fn a_c_header_that_only_looks_like_cpp_is_read_as_c() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in [
        (
            "lib.h",
            "#pragma once\nvoid copy(char *restrict to, const char *restrict from);\n",
        ),
        ("lib.hpp", "#pragma once\n"),
        (
            "guard.h",
            "#pragma once\n#include <stdlib.h>\n#ifdef c_plusplus\nextern \"C\" {\n#endif\nstatic inline char *room(void) { char *at = malloc(8); return at; }\n#ifdef c_plusplus\n}\n#endif\n",
        ),
        (
            "text.h",
            "#pragma once\n#include <stdlib.h>\nstatic const char *const name = \"std::string\";\nstatic inline char *room(void) { char *at = malloc(8); return at; }\n",
        ),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        assert_eq!(value["summary"]["errors"], 0, "{value}");
        assert_eq!(value["summary"]["complete"], true, "{value}");
    }
}

#[test]
fn a_header_that_promises_c_shows_its_c_errors_when_c_includes_it() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let guarded = |body: &str| {
        format!(
            "#pragma once\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\n{body}#ifdef __cplusplus\n}}\n#endif\n"
        )
    };
    for (rel, text) in [
        ("api.h", guarded("bool api_ready(void);\n")),
        ("api.cpp", "#include \"api.h\"\n".to_owned()),
        (
            "z.h",
            guarded("struct z_ctx {\n  int fd;\n};\nint z_open(z_ctx *ctx);\n"),
        ),
        ("z.hpp", "#pragma once\n#include \"z.h\"\n".to_owned()),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        assert_eq!(compile_errors(&value), BTreeSet::new(), "{value}");
        assert_eq!(value["summary"]["complete"], true, "{value}");
    }
    std::fs::write(
        root.join("user.c"),
        "#include \"api.h\"\n#include \"z.h\"\n",
    )
    .unwrap();
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        let found = compile_errors(&value);
        assert!(
            found.contains(&("api.h", 5)) && found.contains(&("z.h", 8)),
            "cached {cached}: {value}"
        );
    }
}

#[test]
fn a_cpp_reading_that_brings_a_new_error_is_dropped() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join("temp.h"),
        "#pragma once\nstruct pt { int x; };\nstatic inline void use(const struct pt *p);\nbool ready(void);\nstatic inline void go(void) { use(&(struct pt){1}); }\n",
    )
    .unwrap();
    std::fs::write(root.join("main.cpp"), "int main() { return 0; }\n").unwrap();
    let value = lint_json(&root, &tidy, false);
    assert_eq!(
        found_lines(&value),
        [("temp.h", 4, "clang-tidy/clang-diagnostic-error")].into(),
        "{value}"
    );
}

#[test]
fn a_c_header_with_words_of_cpp_gets_no_errors_of_cpp() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let use_it = "struct pt { int x; };\nstatic inline int use(const struct pt *p) { return p->x; }\nstatic inline int go(void) { return use(&(struct pt){1}); }\n";
    for (rel, start) in [
        (
            "null.h",
            "#ifndef nullptr\n#define nullptr ((void *)0)\n#endif\n",
        ),
        (
            "text.h",
            "#ifdef NEVER\n#error virtual memory is required\n#endif\n",
        ),
        ("bool.h", "#include <stdbool.h>\n"),
    ] {
        std::fs::write(root.join(rel), format!("#pragma once\n{start}{use_it}")).unwrap();
    }
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        assert_eq!(found_lines(&value), BTreeSet::new(), "{value}");
        assert_eq!(value["summary"]["complete"], true, "{value}");
    }
    let lost = format!("static const int *const none = nullptr;\nint f(pt *p);\n{use_it}");
    std::fs::write(root.join("compile_flags.txt"), "-std=c23\n").unwrap();
    std::fs::write(root.join("lost.h"), lost).unwrap();
    let value = lint_json(&root, &tidy, false);
    assert_eq!(compile_errors(&value), [("lost.h", 2)].into(), "{value}");
}

#[test]
fn a_cpp_header_with_its_cpp_in_an_else_branch_is_read_as_cpp() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join("api.h"),
        "#pragma once\n#ifdef IMPORT\n#define API\n#else\nextern \"C\" int start(int argc);\n#endif\n",
    )
    .unwrap();
    std::fs::write(
        root.join("two.h"),
        "#pragma once\n#ifdef USE_BOOST\n#include <boost/shared_ptr.hpp>\n#else\n#include <memory>\n#endif\nstruct V {\n  int size() const;\n  Missing a;\n  AlsoMissing b;\n};\n",
    )
    .unwrap();
    let value = lint_json(&root, &tidy, false);
    assert_eq!(
        compile_errors(&value),
        [("two.h", 9), ("two.h", 10)].into(),
        "{value}"
    );
}

#[test]
fn a_cpp_header_that_looks_like_c_keeps_an_error_that_only_cpp_has() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join("size.h"),
        "#pragma once\nstruct Size { int width() const { return w; } int &ref() { return w; } int w = 0; };\ninline int round_it(double v) { int out{v}; return out; }\n",
    )
    .unwrap();
    std::fs::write(root.join("main.cpp"), "int main() { return 0; }\n").unwrap();
    let value = lint_json(&root, &tidy, false);
    assert_eq!(
        found_lines(&value),
        [
            ("size.h", 3, "clang-tidy/bugprone-narrowing-conversions"),
            ("size.h", 3, "clang-tidy/clang-diagnostic-c++11-narrowing")
        ]
        .into(),
        "{value}"
    );
}

#[test]
fn an_error_in_text_that_c_does_not_see_is_kept() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let narrow = "inline int raw(int v) { unsigned char b[] = {v}; return b[0]; }\n";
    let guard =
        "#ifdef __cplusplus\nextern \"C\" {\n#endif\nbool ready(int v);\n#ifdef __cplusplus\n}\n";
    for (rel, text) in [
        ("twin.h", format!("#pragma once\n{narrow}")),
        ("twin.cpp", "int twin() { return 1; }\n".to_owned()),
        ("block.h", format!("{guard}{narrow}#endif\n")),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let value = lint_json(&root, &tidy, false);
    let rule = "clang-tidy/clang-diagnostic-c++11-narrowing";
    let errors: BTreeSet<(&str, u64, &str)> = found_lines(&value)
        .into_iter()
        .filter(|(_, _, found)| found.starts_with("clang-tidy/clang-diagnostic-"))
        .collect();
    assert_eq!(
        errors,
        [("block.h", 7, rule), ("twin.h", 2, rule)].into(),
        "{value}"
    );
}

#[test]
fn a_library_that_refuses_c_does_not_hide_the_cpp_text_of_its_header() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = project_with_library(
        dir.path(),
        "#ifndef __cplusplus\n#error only for C++\n#endif\n",
        "#pragma once\n#include <library>\n#ifdef __cplusplus\nnamespace demo { broken }\n#endif\n",
    );
    let value = lint_json(&root, &tidy, false);
    assert_eq!(compile_errors(&value), [("vec.h", 4)].into(), "{value}");
}

#[test]
fn a_library_with_many_errors_in_c_does_not_hide_the_errors_of_its_cpp_header() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let library: Vec<String> = (0..30)
        .map(|number| format!("class C{number} {{ public: int a; }};\n"))
        .collect();
    let header: Vec<String> = (0..22)
        .map(|number| format!("Missing{number} make{number}();\n"))
        .collect();
    let root = project_with_library(
        dir.path(),
        &format!("#pragma once\n{}", library.concat()),
        &format!("#include <library>\n{}", header.concat()),
    );
    let value = lint_json(&root, &tidy, false);
    let found = compile_errors(&value);
    assert!(
        found.contains(&("vec.h", 2)) && found.iter().all(|(path, _)| *path == "vec.h"),
        "{value}"
    );
}

#[cfg(unix)]
#[test]
fn a_cpp_reading_that_stops_is_reported_and_tried_again() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("vec.h"), "#pragma once\nnamespace demo {}\n").unwrap();
    let flag = dir.path().join("stop");
    let wrapper = dir.path().join("clang-tidy");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ -f '{}' ]; then for a in \"$@\"; do [ \"$a\" = c++-header ] && exit 9; done; fi\nexec '{}' \"$@\"\n",
            flag.display(),
            tidy.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(
        &wrapper,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    std::fs::write(&flag, "").unwrap();
    let stopped = lint_json(&root, &wrapper, true);
    assert_eq!(stopped["summary"]["complete"], false, "{stopped}");
    std::fs::remove_file(&flag).unwrap();
    let value = lint_json(&root, &wrapper, true);
    assert_eq!(value["summary"]["complete"], true, "{value}");
    assert_eq!(value["summary"]["errors"], 0, "{value}");
}

#[cfg(unix)]
fn crashing_on(dir: &Path, tidy: &Path, cases: &str) -> (PathBuf, PathBuf) {
    let flag = dir.join("stop");
    let wrapper = dir.join("clang-tidy");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nif [ -f '{}' ]; then\n  case \"$*\" in\n{cases}  esac\n  if [ -n \"$stop\" ]; then\n    '{}' \"$@\" > /dev/null\n    echo 'Stack dump:' >&2\n    exit 9\n  fi\nfi\nexec '{}' \"$@\"\n",
            flag.display(),
            tidy.display(),
            tidy.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(
        &wrapper,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    (wrapper, flag)
}

#[cfg(unix)]
fn is_unchecked_while_it_stops(root: &Path, wrapper: &Path, flag: &Path, rel: &str, errors: usize) {
    std::fs::write(flag, "").unwrap();
    for _ in 0..2 {
        let stopped = lint_json(root, wrapper, true);
        assert_eq!(stopped["summary"]["complete"], false, "{stopped}");
        let failed = stopped["failed"].as_array().unwrap();
        assert!(
            failed
                .iter()
                .any(|item| item["message"].as_str().unwrap().contains(rel)),
            "{rel}: {stopped}"
        );
    }
    std::fs::remove_file(flag).unwrap();
    let value = lint_json(root, wrapper, true);
    assert_eq!(value["summary"]["complete"], true, "{value}");
    assert_eq!(compile_errors(&value).len(), errors, "{value}");
}

#[cfg(unix)]
#[test]
fn a_second_reading_that_stops_leaves_the_header_unchecked() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("main.cpp"), "int main() { return 0; }\n").unwrap();
    let (wrapper, flag) = crashing_on(
        dir.path(),
        &tidy,
        "    *cpp.h*c++-header*) stop=1 ;;\n    *c++-header*) ;;\n    *c.h*) stop=1 ;;\n",
    );
    for (rel, text, errors) in [
        ("cpp.h", "constexpr int size = 1;\n", 0),
        (
            "c.h",
            "#include <stdlib.h>\nextern \"C\" int start(int argc);\nMissing broken(void);\n",
            1,
        ),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
        is_unchecked_while_it_stops(&root, &wrapper, &flag, rel, errors);
        std::fs::remove_file(root.join(rel)).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn a_header_is_unchecked_while_the_source_that_includes_it_stops() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(&root).unwrap();
    for (rel, text) in [
        ("part.h", "#ifndef READY\n#error need READY\n#endif\n"),
        ("user.c", "#define READY\n#include \"part.h\"\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let (wrapper, flag) = crashing_on(dir.path(), &tidy, "    *user.c*) stop=1 ;;\n");
    is_unchecked_while_it_stops(&root, &wrapper, &flag, "part.h", 0);
}

#[cfg(unix)]
#[test]
fn a_header_beside_a_database_is_unchecked_while_its_cpp_reading_stops() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(&root).unwrap();
    for (rel, text) in [
        ("size.h", "constexpr int size = 1;\n"),
        ("size.c", "int size_of(void) { return 1; }\n"),
        ("main.cpp", "int main() { return 0; }\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let commands: Vec<serde_json::Value> = [("size.c", "clang"), ("main.cpp", "clang++")]
        .into_iter()
        .map(|(rel, compiler)| {
            serde_json::json!({
                "directory": root.to_string_lossy(),
                "file": rel,
                "arguments": [compiler, "-c", rel],
            })
        })
        .collect();
    std::fs::write(
        root.join("compile_commands.json"),
        serde_json::to_string(&commands).unwrap(),
    )
    .unwrap();
    let (wrapper, flag) = crashing_on(dir.path(), &tidy, "    *size.h*c++-header*) stop=1 ;;\n");
    is_unchecked_while_it_stops(&root, &wrapper, &flag, "size.h", 0);
}

#[test]
fn a_header_that_cpp_includes_keeps_an_error_that_only_cpp_has() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in [
        (
            "table.h",
            "#pragma once\n#ifdef USE_STL\n#include <vector>\n#endif\nstatic const unsigned char table[] = {300, 1};\n",
        ),
        ("main.cpp", "int main() { return 0; }\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let narrowing = ("table.h", 5, "clang-tidy/clang-diagnostic-c++11-narrowing");
    let is_reported = || {
        [true, true, false].map(|cached| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
            _ = command.args(["lint", "--output-format", "json"]);
            if !cached {
                _ = command.arg("--no-cache");
            }
            let output = command
                .arg("table.h")
                .current_dir(&root)
                .env("RASP_CLANG_TIDY", &tidy)
                .env("RASP_CACHE_DIR", root.join(".rasp-test-cache"))
                .env_remove("RASP_NO_CACHE")
                .env_remove("GITHUB_ACTIONS")
                .output()
                .unwrap();
            let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            found_lines(&value).contains(&narrowing)
        })
    };
    assert_eq!(is_reported(), [false; 3]);
    std::fs::write(
        root.join("main.cpp"),
        "#include \"table.h\"\nint main() { return table[0]; }\n",
    )
    .unwrap();
    assert_eq!(is_reported(), [true; 3]);
}

#[test]
fn a_fragment_of_a_header_is_not_linted_on_its_own() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join("vec.h"),
        "#pragma once\nnamespace demo {\nstruct Vec {\n  int size() const;\n};\n} // namespace demo\n#include \"vec.ipp\"\n",
    )
    .unwrap();
    for fragment in ["vec.ipp", "vec.inl"] {
        std::fs::write(
            root.join(fragment),
            "inline int demo::Vec::size() const { return 0; }\n",
        )
        .unwrap();
    }
    let value = lint_json(&root, &tidy, false);
    assert_eq!(value["diagnostics"].as_array().unwrap().len(), 0, "{value}");
    assert_eq!(value["failed"].as_array().map_or(0, Vec::len), 0, "{value}");
    assert_eq!(value["summary"]["complete"], true, "{value}");
}

#[test]
fn a_nested_clang_tidy_file_that_disables_every_check_silences_only_its_folder() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    let source = "int size(int *p) {\n  return sizeof(p) / sizeof(int *);\n}\n";
    for rel in ["src/a.c", "gen/b.c"] {
        std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
        std::fs::write(root.join(rel), source).unwrap();
    }
    std::fs::write(root.join("gen/.clang-tidy"), "Checks: '-*'\n").unwrap();
    for root_config in [None, Some("Checks: '-*,bugprone-*'\n")] {
        if let Some(config) = root_config {
            std::fs::write(root.join(".clang-tidy"), config).unwrap();
        }
        for cached in [true, true, false] {
            let value = lint_json(&root, &tidy, cached);
            let rules: Vec<(&str, &str)> = value["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| (d["path"].as_str().unwrap(), d["rule"].as_str().unwrap()))
                .collect();
            assert_eq!(
                rules,
                [("src/a.c", "clang-tidy/bugprone-sizeof-expression")],
                "root config {root_config:?}, cached {cached}: {value}"
            );
            assert_eq!(
                value["failed"].as_array().map_or(0, Vec::len),
                0,
                "root config {root_config:?}, cached {cached}: {value}"
            );
        }
    }
}

fn skipped_files(report: &serde_json::Value) -> Vec<(String, String)> {
    report["skipped"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|file| {
            let text = |key: &str| file[key].as_str().unwrap().to_owned();
            (text("path"), text("reason"))
        })
        .collect()
}

#[test]
fn cuda_files_get_no_error_when_cuda_is_missing() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let size = "__device__ inline int size(int *p) { return sizeof(p) / sizeof(int *); }\n";
    std::fs::write(root.join("size.cuh"), format!("#pragma once\n{size}")).unwrap();
    std::fs::write(root.join("kernel.cu"), size).unwrap();
    std::fs::write(
        root.join("host.c"),
        "int size(int *p) { return sizeof(p) / sizeof(int *); }\n",
    )
    .unwrap();
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--output-format", "json", "."])
            .current_dir(&root)
            .env("RASP_CLANG_TIDY", &tidy)
            .env("PATH", "/usr/bin:/bin")
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let found: Vec<(String, String)> = value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                let text = |key: &str| d[key].as_str().unwrap().to_owned();
                (text("path"), text("rule"))
            })
            .collect();
        let skipped = skipped_files(&value);
        (
            found,
            skipped,
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let wanted = |paths: &[&str]| -> Vec<(String, String)> {
        paths
            .iter()
            .map(|path| {
                (
                    (*path).to_owned(),
                    "clang-tidy/bugprone-sizeof-expression".to_owned(),
                )
            })
            .collect()
    };
    let waiting = "waiting for the CUDA toolkit, which it is written for";
    for _ in 0..2 {
        let (found, skipped, stderr) = run();
        assert_eq!(
            found,
            wanted(&["host.c", "kernel.cu", "size.cuh"]),
            "{stderr}"
        );
        assert_eq!(
            skipped,
            ["kernel.cu", "size.cuh"].map(|path| (path.to_owned(), waiting.to_owned())),
            "{stderr}"
        );
    }
    let command = |file: &str| {
        serde_json::json!({
            "directory": root,
            "file": file,
            "arguments": [
                "clang", "-x", "cuda", "-nocudainc", "-nocudalib",
                "-D__device__=__attribute__((device))",
                "-Wno-pragma-once-outside-header", "-c", file,
            ],
        })
    };
    let commands = serde_json::json!([
        command("size.cuh"),
        command("kernel.cu"),
        {"directory": root, "file": "host.c", "arguments": ["clang", "-c", "host.c"]},
    ]);
    std::fs::write(root.join("compile_commands.json"), commands.to_string()).unwrap();
    let (found, skipped, stderr) = run();
    assert_eq!(
        found,
        wanted(&["host.c", "kernel.cu", "size.cuh"]),
        "{stderr}"
    );
    assert!(skipped.is_empty(), "{skipped:?}");
    assert!(!stderr.contains("CUDA"), "{stderr}");
}

#[test]
fn cuda_files_that_compile_without_cuda_keep_every_finding() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in [
        ("clean.cu", "int one() { return 1; }\n"),
        (
            "empty.cuh",
            "#pragma once\ninline int two(int x) {\n  if (x == 1); { return 2; }\n  return x;\n}\n",
        ),
        ("wrong.cu", "int three() { return undefined_thing; }\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let value = lint_json(&root, &tidy, true);
    let found: Vec<(&str, &str)> = value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["path"].as_str().unwrap(), d["rule"].as_str().unwrap()))
        .collect();
    assert!(
        found.contains(&("empty.cuh", "clang-tidy/clang-diagnostic-empty-body")),
        "{value}"
    );
    assert!(
        found.iter().all(|(path, _)| *path == "empty.cuh"),
        "{value}"
    );
    assert_eq!(
        skipped_files(&value),
        [(
            "wrong.cu".to_owned(),
            "waiting for the CUDA toolkit, which it is written for".to_owned()
        )],
        "{value}"
    );
}

#[test]
fn a_correct_header_gets_no_compile_error_from_its_neighbours() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let size = "static inline int size(int *p) { return sizeof(p) / sizeof(int *); }\n";
    let c =
        "static inline int *made(void *restrict new) {\n  int *class = new;\n  return class;\n}\n";
    for (rel, text) in [
        (
            "vec.h",
            "#pragma once\n#include <cstddef>\nclass Vec {\n  float x = 0;\npublic:\n  float length() const;\n};\n#include \"vec.inl\"\n",
        ),
        (
            "vec.inl",
            "inline float Vec::length() const { return x; }\n",
        ),
        (
            "tail.ipp",
            "inline float Tail::length() const { return x; }\n",
        ),
        ("own.h", size),
        (
            "ring.h",
            "static inline int *ring(void *from) {\n  int *p = from;\n  int namespace;\n  namespace = 1;\n  return namespace ? p : 0;\n}\n",
        ),
        ("ring.hpp", "class Ring {};\n"),
        (
            "calls.inl",
            "static inline void put(int a) { log_it(a); }\n",
        ),
        (
            "calls.c",
            "static void log_it(int a) { (void)a; }\n#include \"calls.inl\"\nvoid run(void) { put(1); }\n",
        ),
        ("table.h++", "Row rows[] = {{1, 2}};\n"),
        ("twin.h", c),
        ("twin.cpp", "int twin();\n"),
        (
            "bom.h",
            &format!(
                "\u{feff}#ifdef __cplusplus\nextern \"C\" {{\n#endif\n{c}#ifdef __cplusplus\n}}\n#endif\n"
            ),
        ),
        (
            "glob.h",
            &format!(
                "static const char *const all = \"src/*\";\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\n/* c */\n{c}#ifdef __cplusplus\n}}\n#endif\n"
            ),
        ),
        (
            "elif.h",
            &format!("#if 0\n#elif defined(__cplusplus)\nclass A;\n#endif\n{c}"),
        ),
        (
            "off.h",
            &format!("#if 0\nclass A {{\npublic:\n}};\n#endif\n{c}"),
        ),
        (
            "text.h",
            &format!("static const char *const name = \"std::move\";\n{c}"),
        ),
        ("label.h", &format!("enum mode {{\n  private\n}};\n{c}")),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        let found: Vec<(&str, &str)> = value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| (d["path"].as_str().unwrap(), d["rule"].as_str().unwrap()))
            .collect();
        assert_eq!(
            found,
            [("own.h", "clang-tidy/bugprone-sizeof-expression")],
            "{value}"
        );
        let skipped = skipped_files(&value);
        assert_eq!(skipped.len(), 1, "{value}");
        assert!(
            skipped[0].0 == "table.h++"
                && skipped[0].1.contains("without the file that includes it"),
            "{skipped:?}"
        );
    }
}

#[test]
fn a_broken_header_keeps_the_errors_of_its_own_language() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in [
        (
            "bar.h",
            "#pragma once\n#include <string>\nMissing first();\nAlsoMissing second();\n",
        ),
        ("bar.cpp", "int bar() { return 1; }\n"),
        (
            "part.h++",
            "#include <vector>\nMissing first();\nAlsoMissing second();\n",
        ),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        let found: Vec<(&str, u64)> = value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| (d["path"].as_str().unwrap(), d["line"].as_u64().unwrap()))
            .collect();
        assert_eq!(found, [("bar.h", 3), ("bar.h", 4)], "{value}");
        let skipped = skipped_files(&value);
        assert_eq!(skipped.len(), 1, "{value}");
        assert!(
            skipped[0].0 == "part.h++" && skipped[0].1.contains("'Missing'"),
            "{skipped:?}"
        );
    }
}

#[cfg(unix)]
fn until_the_clock_of_the_files_is_past(file: &Path) {
    const FAR_ENOUGH: std::time::Duration = std::time::Duration::from_millis(100);
    let changed = |path: &Path| std::fs::metadata(path).unwrap().modified().unwrap();
    let enough = changed(file) + FAR_ENOUGH;
    let folder = tempfile::tempdir().unwrap();
    let probe = folder.path().join("probe");
    loop {
        std::fs::write(&probe, "").unwrap();
        if changed(&probe) > enough {
            break;
        }
        std::thread::yield_now();
    }
}

#[cfg(unix)]
#[test]
fn a_part_that_does_not_compile_alone_is_checked_once() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let tools = tempfile::tempdir().unwrap();
    let (fake, log) = (tools.path().join("tidy"), tools.path().join("log"));
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\ncase \"$*\" in *part.h++*) echo run >> '{}';; esac\nexec '{}' \"$@\"\n",
            log.display(),
            tidy.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        root.join("part.h++"),
        "inline int Vec::size() const { return 1; }\n",
    )
    .unwrap();
    let runs = || {
        std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .count()
    };
    until_the_clock_of_the_files_is_past(&root.join("part.h++"));
    let cache = tempfile::tempdir().unwrap();
    let lint = || lint_json_with(&root, &fake, true, cache.path());
    let first = lint();
    let cold = runs();
    assert!(cold > 0, "{first}");
    let second = lint();
    assert_eq!(second["skipped"], first["skipped"]);
    assert_eq!(skipped_files(&second).len(), 1, "{second}");
    assert_eq!(runs(), cold, "the second run started clang-tidy again");
}

#[test]
fn a_warning_that_the_project_makes_an_error_is_still_reported() {
    let Some(tidy) = official() else {
        return;
    };
    let unused = "inline int half(int a) { int unused; return a / 2; }\n";
    let pragma = "#pragma clang diagnostic error \"-Wunused-variable\"\n";
    for (config, start) in [
        (
            "Checks: \"clang-diagnostic-*\"\nExtraArgs: [\"-Wall\", \"-Werror\"]\n",
            "",
        ),
        (
            "Checks: \"clang-diagnostic-*\"\nExtraArgs: [\"-Wall\"]\nWarningsAsErrors: \"*\"\n",
            "",
        ),
        ("Checks: \"clang-diagnostic-*\"\n", pragma),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join(".clang-tidy"), config).unwrap();
        for rel in ["a.h++", "b.cu", "c.h", "d.hpp"] {
            std::fs::write(root.join(rel), format!("{start}{unused}")).unwrap();
        }
        let cast = "static inline int cut(double d) { return (int)d; }\n";
        let old_style = start.replace("unused-variable", "old-style-cast");
        std::fs::write(root.join("e.h"), format!("{old_style}{cast}")).unwrap();
        std::fs::write(root.join("e.cpp"), "int e() { return 1; }\n").unwrap();
        let value = lint_json(&root, &tidy, true);
        let found: Vec<&str> = value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["severity"] == "error")
            .map(|d| d["path"].as_str().unwrap())
            .collect();
        let mut wanted = vec!["a.h++", "b.cu", "c.h", "d.hpp"];
        if !start.is_empty() {
            wanted.push("e.h");
        }
        assert_eq!(found, wanted, "{config}{start}: {value}");
        assert_eq!(value["failed"].as_array().unwrap().len(), 0, "{value}");
    }
}

#[test]
fn a_clang_tidy_file_that_cannot_be_read_leaves_its_folder_unchecked() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    let source = "int size(int *p) {\n  return sizeof(p) / sizeof(int *);\n}\n";
    for rel in ["src/a.c", "broken/b.c"] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
    }
    std::fs::write(root.join("broken/.clang-tidy"), "Checks: [\n").unwrap();
    for cached in [true, true, false] {
        let value = lint_json(&root, &tidy, cached);
        let rules: Vec<(&str, &str)> = value["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| (d["path"].as_str().unwrap(), d["rule"].as_str().unwrap()))
            .collect();
        assert_eq!(
            rules,
            [("src/a.c", "clang-tidy/bugprone-sizeof-expression")],
            "cached {cached}: {value}"
        );
        assert_eq!(value["summary"]["complete"], false, "{value}");
        let failed = value["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{value}");
        assert_eq!(
            failed[0]["message"],
            "clang-tidy could not lint broken/b.c: broken/.clang-tidy could not be read: Could not find closing ]!",
            "{value}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_file_with_a_line_break_in_its_name_is_named_and_blames_no_other() {
    let Some(tidy) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let broken = "int missing(int a) {\n  if (a) {\n    return 1;\n  }\n}\n";
    std::fs::write(dir.path().join("new\nline.c"), broken).unwrap();
    std::fs::write(dir.path().join("line.c"), "int keep(void) { return 1; }\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--output-format", "json", "."])
        .current_dir(dir.path())
        .env("RASP_CLANG_TIDY", &tidy)
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["diagnostics"], serde_json::json!([]), "{report}");
    let failed = report["failed"].to_string();
    assert!(failed.contains("new\\\\x0Aline.c"), "{report}");
    assert_eq!(output.status.code(), Some(2), "{report}");
}

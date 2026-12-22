use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn official() -> Option<(PathBuf, PathBuf)> {
    if let (Some(java), Some(jar)) = (
        std::env::var_os("RASP_PARITY_JAVA"),
        std::env::var_os("RASP_PARITY_KTLINT"),
    ) {
        return Some((PathBuf::from(java), PathBuf::from(jar)));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_JAVA and RASP_PARITY_KTLINT must point at Java and the official ktlint in CI"
    );
    None
}

const FILES: &[(&str, &str)] = &[
    (
        "src/main/kotlin/App.kt",
        "package demo\nimport java.io.File\nfun main( ) {\n  val x=1\n    println( x )\n}\n",
    ),
    (
        "src/main/kotlin/Model.kt",
        "package demo\n\nclass Model(val name:String,val age:Int){\n    fun greet():String{ return \"hi \"+name }\n}\n",
    ),
    (
        "build.gradle.kts",
        "plugins {\n  kotlin(\"jvm\") version \"2.3.0\"\n}\n",
    ),
];

type Key = (String, u64, u64, String);

fn project(extra: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in FILES.iter().chain(extra) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn ktlint(java: &Path, jar: &Path, root: &Path, args: &[&str]) {
    let files = FILES.iter().map(|(rel, _)| *rel);
    drop(ktlint_on(java, jar, root, args, files));
}

fn ktlint_on<'a>(
    java: &Path,
    jar: &Path,
    root: &Path,
    args: &[&str],
    files: impl Iterator<Item = &'a str>,
) -> std::process::Output {
    Command::new(java)
        .args(["-Xlog:disable", "-Xlog:all=warning:stderr"])
        .arg("-jar")
        .arg(jar)
        .args(args)
        .args(files)
        .current_dir(root)
        .output()
        .unwrap()
}

fn ktlint_findings(java: &Path, jar: &Path, root: &Path) -> BTreeSet<Key> {
    let files: Vec<&str> = FILES.iter().map(|(rel, _)| *rel).collect();
    ktlint_findings_on(java, jar, root, &files)
}

fn ktlint_findings_on(java: &Path, jar: &Path, root: &Path, files: &[&str]) -> BTreeSet<Key> {
    let reports = tempfile::tempdir().unwrap();
    let report = reports.path().join("ktlint.json");
    let reporter = format!("--reporter=json,output={}", report.display());
    let args = [&reporter, "--log-level=error"];
    drop(ktlint_on(java, jar, root, &args, files.iter().copied()));
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    let mut keys = BTreeSet::new();
    for report in value.as_array().unwrap() {
        let file = PathBuf::from(report["file"].as_str().unwrap());
        let rel = dunce::simplified(&file)
            .strip_prefix(dunce::simplified(root))
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        for error in report["errors"].as_array().unwrap() {
            _ = keys.insert((
                rel.clone(),
                error["line"].as_u64().unwrap(),
                error["column"].as_u64().unwrap(),
                format!(
                    "ktlint/{}",
                    error["rule"].as_str().unwrap().replace(':', "/")
                ),
            ));
        }
    }
    keys
}

fn rasp(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_JAVA", "no-java")
        .env_remove("JAVA_HOME")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn rasp_findings(root: &Path) -> BTreeSet<Key> {
    findings(&rasp(root, &["lint", "--output-format", "json", "."]))
}

fn findings(output: &std::process::Output) -> BTreeSet<Key> {
    assert!(
        output.status.code().is_some_and(|code| code < 2),
        "rasp lint failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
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
fn lint_matches_ktlint() {
    let Some((java, jar)) = official() else {
        return;
    };
    let (_dir, root) = project(&[]);
    let want = ktlint_findings(&java, &jar, &root);
    assert!(want.len() > 5, "the corpus triggers ktlint");
    assert_eq!(rasp_findings(&root), want);
}

#[test]
fn lint_respects_editorconfig_and_rasp_rules() {
    let Some((java, jar)) = official() else {
        return;
    };
    let (_dir, root) = project(&[(
        ".editorconfig",
        "root = true\n\n[*.{kt,kts}]\nindent_size = 2\nktlint_standard_no-unused-imports = disabled\n",
    )]);
    let want = ktlint_findings(&java, &jar, &root);
    assert!(
        want.iter()
            .all(|k| k.3 != "ktlint/standard/no-unused-imports"),
        "editorconfig applies"
    );
    assert_eq!(rasp_findings(&root), want);
    std::fs::write(
        root.join("rasp.toml"),
        "[rules]\n\"ktlint/standard/paren-spacing\" = \"off\"\n",
    )
    .unwrap();
    let filtered: BTreeSet<Key> = want
        .into_iter()
        .filter(|k| k.3 != "ktlint/standard/paren-spacing")
        .collect();
    assert_eq!(rasp_findings(&root), filtered);
}

#[test]
fn fmt_and_fix_match_ktlint_format() {
    let Some((java, jar)) = official() else {
        return;
    };
    let (_expected_dir, expected) = project(&[]);
    ktlint(&java, &jar, &expected, &["--format", "--log-level=error"]);
    for args in [&["fmt", "."][..], &["lint", "--fix", "."][..]] {
        let (_dir, root) = project(&[]);
        drop(rasp(&root, args));
        for (rel, original) in FILES {
            let got = std::fs::read_to_string(root.join(rel)).unwrap();
            assert_ne!(got, *original, "{rel} was rewritten by rasp {args:?}");
            assert_eq!(
                got,
                std::fs::read_to_string(expected.join(rel)).unwrap(),
                "{rel} differs from ktlint --format after rasp {args:?}"
            );
        }
    }
}

#[test]
fn fmt_check_lists_kotlin_files_without_writing() {
    let Some((java, jar)) = official() else {
        return;
    };
    let nested = [
        ("nested/.editorconfig", "[*.kt]\nindent_size = 2\n"),
        (
            "nested/Two.kt",
            "package demo\n\nfun two( ):Int{\n        return 2\n}\n",
        ),
    ];
    let broken = ("src/main/kotlin/Broken.kt", "fun main( {\n");
    let (_expected_dir, expected) = project(&nested);
    let targets: Vec<&str> = FILES
        .iter()
        .chain(&nested)
        .map(|(rel, _)| *rel)
        .filter(|rel| {
            Path::new(rel).extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("kt") || ext.eq_ignore_ascii_case("kts")
            })
        })
        .collect();
    drop(
        Command::new(&java)
            .arg("-jar")
            .arg(&jar)
            .args(["--format", "--log-level=error"])
            .args(&targets)
            .current_dir(&expected)
            .output()
            .unwrap(),
    );
    let all: Vec<(&str, &str)> = nested.iter().copied().chain([broken]).collect();
    let (_dir, root) = project(&all);
    let check = rasp(&root, &["fmt", "--check", "."]);
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
    assert!(!check.status.success(), "check fails: {printed}");
    assert!(
        printed.contains("Broken.kt") && printed.contains("Not a valid Kotlin file"),
        "invalid file reported: {printed}"
    );
    for rel in &targets {
        assert!(printed.contains(rel), "{rel} listed: {printed}");
        let original = FILES
            .iter()
            .chain(&nested)
            .find(|(name, _)| name == rel)
            .map(|(_, text)| *text)
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join(rel)).unwrap(),
            original,
            "{rel} untouched by --check"
        );
    }
    drop(rasp(&root, &["fmt", "."]));
    for rel in &targets {
        assert_eq!(
            std::fs::read_to_string(root.join(rel)).unwrap(),
            std::fs::read_to_string(expected.join(rel)).unwrap(),
            "{rel} matches ktlint --format"
        );
    }
}

fn rasp_cached(root: &Path, cache: Option<&Path>, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env_remove("GITHUB_ACTIONS");
    _ = match cache {
        Some(dir) => command
            .env("RASP_CACHE_DIR", dir)
            .env_remove("RASP_NO_CACHE"),
        None => command.env("RASP_NO_CACHE", "1"),
    };
    let output = command.output().unwrap();
    let time = regex::Regex::new(r"\b\d+(?:\.\d+)?(?:ns|µs|us|ms|s)\b").unwrap();
    format!(
        "exit {:?}\n{}",
        output.status.code(),
        time.replace_all(
            &format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
            "<time>"
        )
    )
}

#[test]
fn cached_kotlin_fmt_matches_an_uncached_run() {
    let (_dir, root) = project(&[(
        "src/main/kotlin/Clean.kt",
        "package demo\n\nfun clean(): Int = 1\n",
    )]);
    let cache = tempfile::tempdir().unwrap();
    let check = ["fmt", "--check", "."];
    let uncached = rasp_cached(&root, None, &check);
    assert!(uncached.contains("App.kt"), "Kotlin is checked: {uncached}");
    assert_eq!(
        rasp_cached(&root, Some(cache.path()), &check),
        uncached,
        "cold"
    );
    assert_eq!(
        rasp_cached(&root, Some(cache.path()), &check),
        uncached,
        "warm"
    );
    std::fs::write(
        root.join(".editorconfig"),
        "[*.{kt,kts}]\nindent_size = 2\n",
    )
    .unwrap();
    let configured = rasp_cached(&root, None, &check);
    assert_ne!(configured, uncached, "editorconfig changes the result");
    assert_eq!(
        rasp_cached(&root, Some(cache.path()), &check),
        configured,
        "after an editorconfig change"
    );
}

const STYLES: [(&str, &str); 4] = [
    ("default", ""),
    (
        "official",
        "ktlint_experimental = enabled\nktlint_standard_no-unused-imports = enabled\nktlint_standard_max-line-length = enabled\n",
    ),
    (
        "intellij",
        "ktlint_code_style = intellij_idea\nktlint_experimental = enabled\nindent_style = tab\n",
    ),
    (
        "android",
        "ktlint_code_style = android_studio\nmax_line_length = 60\nindent_size = 2\n",
    ),
];

const SAMPLES: [&str; 6] = [
    include_str!("fixtures/kotlin/expressions.txt"),
    include_str!("fixtures/kotlin/imports_and_commas.txt"),
    include_str!("fixtures/kotlin/indentation.txt"),
    include_str!("fixtures/kotlin/naming_and_blank_lines.txt"),
    include_str!("fixtures/kotlin/signatures.txt"),
    include_str!("fixtures/kotlin/spacing.txt"),
];

fn samples() -> Vec<(&'static str, &'static str)> {
    let mut found = Vec::new();
    for mut rest in SAMPLES {
        while let Some((header, text)) = rest
            .strip_prefix("== ")
            .and_then(|rest| rest.split_once('\n'))
        {
            let (length, name) = header.split_once(' ').unwrap();
            let (source, after) = text.split_at(length.parse().unwrap());
            found.push((name, source));
            rest = after.strip_prefix('\n').unwrap();
        }
        assert!(rest.is_empty(), "{rest}");
    }
    found
}

fn styled_samples() -> (tempfile::TempDir, PathBuf, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let mut files = Vec::new();
    for (style, properties) in STYLES {
        std::fs::create_dir_all(root.join(style)).unwrap();
        std::fs::write(
            root.join(style).join(".editorconfig"),
            format!("root = true\n\n[*]\n{properties}"),
        )
        .unwrap();
        for (index, (name, source)) in samples().iter().enumerate() {
            let rel = format!("{style}/{index}/{name}");
            let path = root.join(&rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
            files.push(rel);
        }
    }
    (dir, root, files)
}

#[test]
fn every_sample_has_the_findings_of_ktlint() {
    let Some((java, jar)) = official() else {
        return;
    };
    let (_dir, root, files) = styled_samples();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let want = ktlint_findings_on(&java, &jar, &root, &files);
    let got = rasp_findings(&root);
    let missing: Vec<&Key> = want.difference(&got).take(10).collect();
    let extra: Vec<&Key> = got.difference(&want).take(10).collect();
    assert!(want.len() > 10_000, "{}", want.len());
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing {missing:#?}\nextra {extra:#?}"
    );
}

#[test]
fn every_sample_has_the_format_of_ktlint_and_stays_the_same() {
    let Some((java, jar)) = official() else {
        return;
    };
    let (_dir, root, files) = styled_samples();
    let (_expected_dir, expected, _) = styled_samples();
    let args = ["--format", "--log-level=error"];
    let format = || {
        drop(ktlint_on(
            &java,
            &jar,
            &expected,
            &args,
            files.iter().map(String::as_str),
        ));
    };
    let read = |root: &Path, rel: &String| std::fs::read(root.join(rel)).unwrap();
    let before: Vec<_> = files.iter().map(|rel| read(&root, rel)).collect();
    format();
    let first: Vec<_> = files.iter().map(|rel| read(&expected, rel)).collect();
    let run = rasp(&root, &["fmt", "."]);
    let printed = String::from_utf8_lossy(&run.stderr) + String::from_utf8_lossy(&run.stdout);
    let got: Vec<_> = files.iter().map(|rel| read(&root, rel)).collect();
    drop(rasp(&root, &["fmt", "."]));
    format();
    let mut refused = 0;
    let mut settled = 0;
    let mut wrong = Vec::new();
    for (index, rel) in files.iter().enumerate() {
        assert_eq!(read(&root, rel), got[index], "a second run changed {rel}");
        if got[index] == first[index] {
            continue;
        }
        if got[index] == before[index] && printed.contains(rel.as_str()) {
            refused += 1;
        } else if read(&expected, rel) != first[index] {
            settled += 1;
        } else {
            wrong.push(rel);
        }
    }
    assert!(wrong.is_empty(), "{} files differ: {wrong:#?}", wrong.len());
    assert_eq!((refused, settled), (185, 81), "{printed}");
}

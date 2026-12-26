use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
    let mut child = Command::new(java)
        .args(["-Xlog:disable", "-Xlog:all=warning:stderr"])
        .arg("-jar")
        .arg(jar)
        .args(args)
        .arg("--patterns-from-stdin")
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let patterns = files.fold(String::new(), |patterns, file| patterns + file + "\0");
    let mut stdin = child.stdin.take().unwrap();
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(patterns.as_bytes()).unwrap());
        let output = child.wait_with_output().unwrap();
        writer.join().unwrap();
        output
    })
}

fn ktlint_findings(java: &Path, jar: &Path, root: &Path) -> BTreeSet<Key> {
    let files: Vec<&str> = FILES.iter().map(|(rel, _)| *rel).collect();
    ktlint_findings_on(java, jar, root, &files)
}

const CRASH: &str = "ktlint/crash of ";

fn crashed_rule(error: &serde_json::Value) -> Option<&str> {
    error["message"]
        .as_str()?
        .strip_prefix("Internal Error (rule '")?
        .split_once('\'')
        .map(|(rule, _)| rule)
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
                crashed_rule(error).map_or_else(
                    || {
                        let rule = error["rule"].as_str().unwrap();
                        format!("ktlint/{}", rule.replace(':', "/"))
                    },
                    |rule| format!("{CRASH}{rule}"),
                ),
            ));
        }
    }
    keys
}

fn rasp(root: &Path, args: &[&str]) -> std::process::Output {
    rasp_with(root, args, &[])
}

fn rasp_with(root: &Path, args: &[&str], env: &[(&str, &str)]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .envs(env.iter().copied())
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
    let errors = String::from_utf8_lossy(&output.stderr);
    let has_only_crashed_rules = errors.lines().all(|line| {
        line.starts_with("rasp: ktlint could not lint ") && line.contains("Internal Error (rule ")
    });
    assert!(
        output
            .status
            .code()
            .is_some_and(|code| code < 2 || (code == 2 && has_only_crashed_rules)),
        "rasp lint failed: {errors}"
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
fn a_ktlint_setting_formats_a_project_whose_build_names_ktfmt() {
    let build = (
        "build.gradle.kts",
        "spotless {\n    kotlin {\n        ktfmt()\n    }\n}\n",
    );
    let config = (
        ".editorconfig",
        "root = true\n[*.{kt,kts}]\nktlint_code_style = ktlint_official\n",
    );
    for (extra, formats) in [(&[build][..], false), (&[build, config][..], true)] {
        let (_dir, root) = project(extra);
        let output = rasp(&root, &["fmt", "."]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            stderr.contains("App.kt belongs to ktfmt"),
            !formats,
            "{stderr}"
        );
        for (rel, original) in FILES.iter().filter(|(rel, _)| rel.starts_with("src")) {
            let got = std::fs::read_to_string(root.join(rel)).unwrap();
            assert_eq!(got != *original, formats, "{rel}\n{stderr}");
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

const RULES_THAT_CAN_BREAK_CODE: [&str; 19] = [
    "standard:string-template-indent",
    "standard:function-expression-body",
    "standard:multiline-expression-wrapping",
    "standard:annotation",
    "standard:multiline-if-else",
    "standard:if-else-bracing",
    "standard:no-unused-imports",
    "standard:lambda-return",
    "standard:unary-op-spacing",
    "standard:class-signature",
    "standard:no-unit-return",
    "standard:no-empty-class-body",
    "standard:string-template",
    "standard:curly-spacing",
    "standard:function-start-of-body-spacing",
    "standard:modifier-order",
    "standard:annotation-ordering",
    "standard:colon-spacing",
    "standard:when-entry-bracing",
];

fn turn_off(file: &Path, rules: &[&str]) {
    let lines: Vec<String> = rules
        .iter()
        .map(|rule| format!("ktlint_{} = disabled\n", rule.replace(':', "_")))
        .collect();
    std::fs::write(
        file.with_file_name(".editorconfig"),
        "[*]\n".to_owned() + &lines.concat(),
    )
    .unwrap();
}

fn formats_without_rules(
    java: &Path,
    jar: &Path,
    files: &[(&String, &[u8])],
    sets: &[&[&str]],
) -> Vec<BTreeSet<Vec<u8>>> {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let mut copies = Vec::new();
    for (at, rules) in sets.iter().enumerate() {
        for (style, properties) in STYLES {
            let style = root.join(at.to_string()).join(style);
            std::fs::create_dir_all(&style).unwrap();
            let config = format!("root = true\n\n[*]\n{properties}");
            std::fs::write(style.join(".editorconfig"), config).unwrap();
        }
        for (rel, text) in files {
            let copy = format!("{at}/{rel}");
            let path = root.join(&copy);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            turn_off(&path, rules);
            copies.push(copy);
        }
    }
    let read = |copy: &String| std::fs::read(root.join(copy)).unwrap();
    let format = |copies: &[&String]| {
        let args = ["--format", "--log-level=error"];
        let paths = copies.iter().map(|copy| copy.as_str());
        drop(ktlint_on(java, jar, &root, &args, paths));
    };
    let every: Vec<&String> = copies.iter().collect();
    format(&every);
    format(&every);
    let mut found = vec![BTreeSet::new(); files.len()];
    let mut different = Vec::new();
    for (at, copy) in copies.iter().enumerate() {
        std::fs::remove_file(root.join(copy).with_file_name(".editorconfig")).unwrap();
        if found[at % files.len()].insert(read(copy)) {
            different.push((at, copy));
        }
    }
    format(&different.iter().map(|(_, copy)| *copy).collect::<Vec<_>>());
    for (at, copy) in different {
        _ = found[at % files.len()].insert(read(copy));
    }
    found
}

fn formats_without_a_rule(
    java: &Path,
    jar: &Path,
    files: &[(&String, &[u8])],
    results: &[&[u8]],
) -> Vec<BTreeSet<Vec<u8>>> {
    const OFTEN: [&[&str]; 8] = [
        &["standard:function-expression-body"],
        &["standard:no-unused-imports"],
        &["standard:lambda-return"],
        &["standard:class-signature"],
        &["standard:when-entry-bracing"],
        &[
            "standard:curly-spacing",
            "standard:function-start-of-body-spacing",
        ],
        &["standard:annotation", "standard:annotation-ordering"],
        &["standard:modifier-order", "standard:annotation-ordering"],
    ];
    let mut others: Vec<&[&str]> = vec![
        &RULES_THAT_CAN_BREAK_CODE,
        &[
            "standard:curly-spacing",
            "standard:function-start-of-body-spacing",
            "standard:colon-spacing",
        ],
    ];
    others.extend(
        RULES_THAT_CAN_BREAK_CODE
            .chunks(1)
            .filter(|rule| !OFTEN.contains(rule)),
    );
    assert_eq!(OFTEN.len() + others.len(), 24);
    let mut found = formats_without_rules(java, jar, files, &OFTEN);
    let left: Vec<usize> = (0..files.len())
        .filter(|at| !found[*at].contains(results[*at]))
        .collect();
    let files: Vec<_> = left.iter().map(|at| files[*at]).collect();
    if !files.is_empty() {
        let more = formats_without_rules(java, jar, &files, &others);
        for (at, more) in left.into_iter().zip(more) {
            found[at].extend(more);
        }
    }
    found
}

#[test]
fn every_sample_has_the_findings_of_ktlint() {
    let Some((java, jar)) = official() else {
        return;
    };
    let (_dir, root, files) = styled_samples();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let mut want = ktlint_findings_on(&java, &jar, &root, &files);
    let run = rasp(&root, &["lint", "--output-format", "json", "."]);
    let got = findings(&run);
    let printed = String::from_utf8_lossy(&run.stdout) + String::from_utf8_lossy(&run.stderr);
    let (_without_dir, without, _) = styled_samples();
    let mut off: BTreeMap<String, Vec<String>> = BTreeMap::new();
    loop {
        let crashes: Vec<Key> = want
            .iter()
            .filter(|key| key.3.starts_with(CRASH))
            .cloned()
            .collect();
        if crashes.is_empty() {
            break;
        }
        for (file, _, _, rule) in &crashes {
            let rule = rule.strip_prefix(CRASH).unwrap();
            let named = printed.lines().any(|line| {
                line.contains(&format!("could not lint {file}: Internal Error"))
                    && line.contains(&format!("(rule '{rule}')"))
            });
            assert!(named, "the crash of {rule} in {file} is not named");
            let rules = off.entry(file.clone()).or_default();
            rules.push(rule.to_owned());
            assert!(rules.len() < 5, "{file} {rules:?}");
            let rules: Vec<&str> = rules.iter().map(String::as_str).collect();
            turn_off(&without.join(file), &rules);
            want.retain(|key| key.0 != *file);
        }
        let again: Vec<&str> = crashes.iter().map(|key| key.0.as_str()).collect();
        want.extend(ktlint_findings_on(&java, &jar, &without, &again));
    }
    assert!(!off.is_empty());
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
    let format = |chosen: &[usize]| {
        let chosen = chosen.iter().map(|index| files[*index].as_str());
        drop(ktlint_on(&java, &jar, &expected, &args, chosen));
    };
    let read = |root: &Path, rel: &String| std::fs::read(root.join(rel)).unwrap();
    let before: Vec<_> = files.iter().map(|rel| read(&root, rel)).collect();
    let comment = regex::Regex::new(r"(?://[^\n]*\n|\*/)\s*(?:catch|finally)\b").unwrap();
    for rel in files.iter().zip(&before).filter_map(|(rel, text)| {
        comment
            .is_match(std::str::from_utf8(text).unwrap())
            .then_some(rel)
    }) {
        std::fs::write(
            expected.join(rel).with_file_name(".editorconfig"),
            "[*]\nktlint_standard_try-catch-finally-spacing = disabled\n",
        )
        .unwrap();
    }
    format(&(0..files.len()).collect::<Vec<_>>());
    let first: Vec<_> = files.iter().map(|rel| read(&expected, rel)).collect();
    let run = rasp(&root, &["fmt", "."]);
    let printed = String::from_utf8_lossy(&run.stderr) + String::from_utf8_lossy(&run.stdout);
    let got: Vec<_> = files.iter().map(|rel| read(&root, rel)).collect();
    drop(rasp(&root, &["fmt", "."]));
    let mut later: Vec<Vec<Vec<u8>>> = vec![Vec::new(); files.len()];
    let mut unsettled: Vec<usize> = (0..files.len())
        .filter(|index| got[*index] != first[*index])
        .collect();
    for _ in 0..4 {
        if unsettled.is_empty() {
            break;
        }
        format(&unsettled);
        unsettled.retain(|index| {
            let text = read(&expected, &files[*index]);
            let is_new = text != *later[*index].last().unwrap_or(&first[*index]);
            later[*index].push(text);
            is_new
        });
    }
    let mut refused = 0;
    let mut settled = 0;
    let mut kept_bars = 0;
    let mut joined = 0;
    let mut kept_strings = 0;
    let string = regex::Regex::new(r#"(?s)"{3}[^"]*\$.*?"{3}\.trimIndent\(\)"#).unwrap();
    let margin = regex::Regex::new(r"\n\s*").unwrap();
    let unindented = |text: &[u8]| {
        let text = String::from_utf8_lossy(text).into_owned();
        string
            .replace_all(&text, |found: &regex::Captures<'_>| {
                margin.replace_all(&found[0], "\n").into_owned()
            })
            .into_owned()
    };
    let unended = |text: &[u8]| String::from_utf8_lossy(text).replace(";\n", "\n");
    let bars = |text: &[u8]| String::from_utf8_lossy(text).matches('|').count();
    let mut wrong = Vec::new();
    for (index, rel) in files.iter().enumerate() {
        assert_eq!(read(&root, rel), got[index], "a second run changed {rel}");
        if got[index] == first[index] {
            continue;
        }
        if got[index] == before[index] && printed.contains(rel.as_str()) {
            refused += 1;
        } else if bars(&first[index]) < bars(&before[index]) {
            assert_eq!(bars(&got[index]), bars(&before[index]), "{rel} lost a bar");
            kept_bars += 1;
        } else if later[index].contains(&got[index]) {
            settled += 1;
        } else if unended(&got[index]) == unended(&first[index]) {
            joined += 1;
        } else if unindented(&got[index]) == unindented(&first[index]) {
            kept_strings += 1;
        } else {
            wrong.push(index);
        }
    }
    let sources: Vec<(&String, &[u8])> = wrong
        .iter()
        .map(|index| (&files[*index], before[*index].as_slice()))
        .collect();
    let results: Vec<&[u8]> = wrong.iter().map(|index| got[*index].as_slice()).collect();
    let formats = formats_without_a_rule(&java, &jar, &sources, &results);
    let total = wrong.len();
    let wrong: Vec<(usize, BTreeSet<Vec<u8>>)> = wrong
        .into_iter()
        .zip(formats)
        .filter(|(index, formats)| !formats.contains(&got[*index]))
        .collect();
    let without_a_rule = total - wrong.len();
    let total = wrong.len();
    let comment = regex::Regex::new(r"(?s)/\*.*?\*/|//[^\n]*").unwrap();
    let code_and_comments = |text: &[u8]| {
        let text = unindented(text);
        let code: Vec<String> = comment
            .replace_all(&text, "")
            .lines()
            .map(|line| line.trim_end().to_owned())
            .filter(|line| !line.is_empty())
            .collect();
        let mut comments: Vec<String> = comment
            .find_iter(&text)
            .map(|found| {
                let is_text = |letter: &char| !letter.is_whitespace() && !"/*".contains(*letter);
                found.as_str().chars().filter(is_text).collect()
            })
            .collect();
        comments.sort_unstable();
        (code, comments)
    };
    let wrong: Vec<(usize, BTreeSet<Vec<u8>>)> = wrong
        .into_iter()
        .filter(|(index, formats)| {
            let result = code_and_comments(&got[*index]);
            !formats
                .iter()
                .chain([&first[*index]])
                .any(|text| code_and_comments(text) == result)
        })
        .collect();
    let kept_comments = total - wrong.len();
    let total = wrong.len();
    let words = |text: &[u8]| {
        let text = unindented(text);
        let mut words: Vec<String> = text
            .lines()
            .filter(|line| !line.starts_with("import "))
            .flat_map(|line| line.split(|letter: char| !letter.is_alphanumeric() && letter != '_'))
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();
        words.sort_unstable();
        words
    };
    let import = regex::Regex::new(r"\bimport\s+([^\s;/]+)").unwrap();
    let imports = |text: &[u8]| -> BTreeSet<String> {
        import
            .captures_iter(&String::from_utf8_lossy(text))
            .map(|found| found[1].to_owned())
            .collect()
    };
    let wrong: Vec<&String> = wrong
        .iter()
        .filter(|(index, formats)| {
            let result = words(&got[*index]);
            let kept = imports(&got[*index]);
            !kept.is_superset(&imports(&first[*index]))
                || !kept.is_subset(&imports(&before[*index]))
                || !formats
                    .iter()
                    .chain([&first[*index]])
                    .any(|text| words(text) == result)
        })
        .map(|(index, _)| &files[*index])
        .collect();
    let kept_order = total - wrong.len();
    assert!(wrong.is_empty(), "{} files differ: {wrong:#?}", wrong.len());
    assert_eq!(
        (
            refused,
            settled,
            kept_bars,
            joined,
            kept_strings,
            without_a_rule,
            kept_comments,
            kept_order
        ),
        (70, 44, 12, 8, 2, 128, 91, 27),
        "{printed}"
    );
}

#[test]
fn paths_with_non_ascii_names_are_linted_and_formatted_without_a_utf8_locale() {
    let Some((java, jar)) = official() else {
        return;
    };
    let source = FILES[1].1;
    let named = "src/main/kotlin/Caf\u{e9}.kt";
    let bracketed = "src/main/kotlin/[id].kt";
    let plain = [("LC_ALL", "C"), ("RASP_NO_CACHE", "1")];
    let (_dir, root) = project(&[(named, source), (bracketed, source)]);
    let found = findings(&rasp_with(
        &root,
        &["lint", "--output-format", "json", "."],
        &plain,
    ));
    let rules = |path: &str| -> BTreeSet<(u64, u64, String)> {
        found
            .iter()
            .filter(|key| key.0 == path)
            .map(|key| (key.1, key.2, key.3.clone()))
            .filter(|key| key.2 != "ktlint/standard/filename")
            .collect()
    };
    let want = rules("src/main/kotlin/Model.kt");
    assert!(!want.is_empty(), "ktlint reports the ASCII path");
    assert_eq!(rules(named), want);
    assert_eq!(rules(bracketed), want);
    let (_expected_dir, expected) = project(&[]);
    ktlint(&java, &jar, &expected, &["--format", "--log-level=error"]);
    drop(rasp_with(&root, &["fmt", "."], &plain));
    for path in ["src/main/kotlin/Model.kt", named, bracketed] {
        assert_eq!(
            std::fs::read_to_string(root.join(path)).unwrap(),
            std::fs::read_to_string(expected.join("src/main/kotlin/Model.kt")).unwrap(),
            "{path}"
        );
    }
}

const TABLE_IN_WHEN: &str = r#"fun table(kind: Int) =
    when (kind) {
        1 -> """
            | name | size |
            |------|------|
              || second
            """.trimIndent()
        2 -> """
            |margin
            |  deeper
            """.trimMargin()
        else -> "none"
    }
"#;

const OPERATOR_IN_WHEN: &str = r#"fun valid(kind: Any, ready: Boolean): Boolean =
    when (kind) {
        is Int -> kind == 2
        else -> ready
            || kind == "x"
    }
"#;

const OPERATOR_FORMATTED: &str = r#"fun valid(
    kind: Any,
    ready: Boolean,
): Boolean =
    when (kind) {
        is Int -> {
            kind == 2
        }

        else -> {
            ready ||
                kind == "x"
        }
    }
"#;

const TABLE_ROWS: [&str; 5] = [
    "\n            | name | size |\n",
    "\n            |------|------|\n",
    "\n              || second\n",
    "\n            |margin\n",
    "\n            |  deeper\n",
];

#[test]
fn lines_that_start_with_a_bar_in_a_when_branch_keep_their_text() {
    let sources = [
        ("src/main/kotlin/Table.kt", TABLE_IN_WHEN),
        ("src/main/kotlin/Operator.kt", OPERATOR_IN_WHEN),
    ];
    for args in [&["fmt", "."][..], &["lint", "--fix", "."][..]] {
        let (_dir, root) = project(&sources);
        for run in 1..=2 {
            drop(rasp(&root, args));
            let table = std::fs::read_to_string(root.join(sources[0].0)).unwrap();
            for row in TABLE_ROWS {
                assert!(
                    table.contains(row),
                    "run {run} of rasp {args:?} lost {row:?}:\n{table}"
                );
            }
            assert_eq!(
                std::fs::read_to_string(root.join(sources[1].0)).unwrap(),
                OPERATOR_FORMATTED,
                "run {run} of rasp {args:?}"
            );
        }
    }
}

#[test]
fn stdin_keeps_a_leading_bar_in_a_when_branch() {
    let (_dir, root) = project(&[]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--stdin-filepath", "src/main/kotlin/Operator.kt"])
        .env("RASP_NO_CACHE", "1")
        .current_dir(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(
        &mut child.stdin.take().unwrap(),
        OPERATOR_IN_WHEN.as_bytes(),
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        OPERATOR_FORMATTED
    );
}

const ACCESSORS_AFTER_SEMICOLONS: &str = r#"class Counter {
    var count = 1; private set
    var total by lazy { 1 }; @Synchronized internal set // note
    var size: Int = 1; get() = field; set(value) { field = value }
    var last = 2; /* kept */ private set; val next = 3

    fun update(): Int {
        val local = 1; set(local)
        return local
    }

    fun set(value: Int) = value

    val sample = """
        var count = 1; private set
        var quoted = 1;
            private set
    """
}

var top = 1; private set
"#;

const ACCESSORS_FORMATTED: &str = r#"class Counter {
    var count = 1
        private set
    var total by lazy { 1 }
        @Synchronized internal set // note
    var size: Int = 1
        get() = field
        set(value) {
            field = value
        }
    var last = 2
        // kept
        private set
    val next = 3

    fun update(): Int {
        val local = 1
        set(local)
        return local
    }

    fun set(value: Int) = value

    val sample = """
        var count = 1; private set
        var quoted = 1;
            private set
    """
}

var top = 1
    private set
"#;

#[test]
fn an_accessor_after_a_semicolon_stays_valid_kotlin() {
    let name = "src/main/kotlin/Counter.kt";
    for args in [&["fmt", "."][..], &["lint", "--fix", "."][..]] {
        let (_dir, root) = project(&[(name, ACCESSORS_AFTER_SEMICOLONS)]);
        for run in 1..=2 {
            drop(rasp(&root, args));
            assert_eq!(
                std::fs::read_to_string(root.join(name)).unwrap(),
                ACCESSORS_FORMATTED,
                "run {run} of rasp {args:?}"
            );
        }
    }
}

const LOOPS_WITHOUT_BODIES: &str = r#"class Drain {
    var count = 1; get() = field

    fun run(queue: java.util.Queue<Int>) {
        while (queue.poll() != null); set(0)
        while (queue.poll() != null); set(count) { it }
        for (i in 1..2); set(1)
        if (queue.isEmpty()); set(2)
    }

    val sql = """
        begin;
        set role admin;
        var a = 1;
            private set
        var b = 1; private set
    """
    val text = "a; ${count.let { if (it > 1) "b; private set" else "c" }}"; private set
}
"#;

const LOOPS_FORMATTED: &str = r#"class Drain {
    var count = 1
        get() = field

    fun run(queue: java.util.Queue<Int>) {
        while (queue.poll() != null);
        set(0)
        while (queue.poll() != null);
        set(count) { it }
        for (i in 1..2);
        set(1)
        if (queue.isEmpty()) ;
        set(2)
    }

    val sql = """
        begin;
        set role admin;
        var a = 1;
            private set
        var b = 1; private set
    """
    val text = "a; ${count.let { if (it > 1) "b; private set" else "c" }}"
        private set
}
"#;

const LOOPS_IN_A_SCRIPT: &str = "fun set(i: Int) {}\nval y = 2;\nset(0)\nwhile (y > 2); set(0)\n";

const SCRIPT_FORMATTED: &str = "fun set(i: Int) {}\nval y = 2;\nset(0)\nwhile (y > 2);\nset(0)\n";

const EMPTY_ELSE: &str =
    "fun run(a: Boolean) {\n    if (a) set(1) else; set(0)\n    val  b = 1\n}\n";

#[test]
fn semicolons_of_empty_loops_and_of_text_stay() {
    let files = [
        (
            "src/main/kotlin/Drain.kt",
            LOOPS_WITHOUT_BODIES,
            LOOPS_FORMATTED,
        ),
        ("drain.main.kts", LOOPS_IN_A_SCRIPT, SCRIPT_FORMATTED),
        ("src/main/kotlin/Else.kt", EMPTY_ELSE, EMPTY_ELSE),
    ];
    let sources = files.map(|(name, source, _)| (name, source));
    std::thread::scope(|scope| {
        for args in [&["fmt", "."][..], &["lint", "--fix", "."][..]] {
            let sources = &sources;
            drop(scope.spawn(move || {
                let (_dir, root) = project(sources);
                for run in 1..=2 {
                    drop(rasp(&root, args));
                    for (name, _, expected) in files {
                        assert_eq!(
                            std::fs::read_to_string(root.join(name)).unwrap(),
                            expected,
                            "{name} after run {run} of rasp {args:?}"
                        );
                    }
                }
            }));
        }
    });
}

#[test]
fn a_file_that_overflows_the_stack_of_ktlint_costs_only_its_own_result() {
    let Some((java, _)) = official() else {
        return;
    };
    let deep = format!("package demo\n\nval x = \"x\"{}\n", " + \"x\"".repeat(3000));
    let (_dir, root) = project(&[("src/main/kotlin/Deep.kt", &deep)]);
    let model = root.join("src/main/kotlin/Model.kt");
    let before = std::fs::read_to_string(&model).unwrap();
    let small_stack = [("JAVA_TOOL_OPTIONS", "-Xss512k")];
    let lint = rasp_with(
        &root,
        &java,
        &["lint", "--output-format", "json"],
        &small_stack,
    );
    let text = String::from_utf8_lossy(&lint.stdout).into_owned();
    assert!(!lint.status.success(), "{text}");
    let report: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(report["failed"].to_string().contains("Deep.kt"), "{text}");
    assert!(
        report["diagnostics"].to_string().contains("Model.kt"),
        "{text}"
    );
    let fmt = rasp_with(&root, &java, &["fmt"], &small_stack);
    let told = format!(
        "{}{}",
        String::from_utf8_lossy(&fmt.stdout),
        String::from_utf8_lossy(&fmt.stderr)
    );
    assert!(!fmt.status.success(), "{told}");
    assert!(told.contains("Deep.kt"), "{told}");
    assert_ne!(std::fs::read_to_string(&model).unwrap(), before, "{told}");
    let kept = std::fs::read_to_string(root.join("src/main/kotlin/Deep.kt")).unwrap();
    assert!(kept == deep, "{told}");
}

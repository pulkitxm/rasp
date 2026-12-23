use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_DART") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_DART must point at the official dart binary in CI"
    );
    let test = std::thread::current().name().unwrap_or("test").to_owned();
    writeln!(
        std::io::stderr(),
        "{test} DID NOT RUN: set RASP_PARITY_DART to a dart binary to compare with it"
    )
    .unwrap();
    None
}

const FILES: &[(&str, &str)] = &[
    ("pubspec.yaml", "name: demo\nenvironment:\n  sdk: ^3.10.0\n"),
    (
        "analysis_options.yaml",
        "linter:\n  rules:\n    - prefer_single_quotes\n    - unnecessary_new\nformatter:\n  page_width: 60\n",
    ),
    (
        "lib/main.dart",
        "import \"dart:io\";\nvoid main( ){\nvar names=new List<String>.empty(growable: true);names.add(\"a\");\nint count = \"x\";\nprint( names );}\n",
    ),
    (
        "lib/src/model.dart",
        "class Model{final String name;Model(this.name);String greet()=>\"hello, \"+name+\" and welcome to the demo app\";}\n",
    ),
];

type Key = (String, u64, u64, String);

fn project() -> (tempfile::TempDir, PathBuf) {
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
    (dir, root)
}

fn rasp(root: &Path, dart: Option<&Path>, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = match dart {
        Some(dart) => command.env("RASP_DART", dart),
        None => command.env_remove("RASP_DART").env("PATH", root),
    };
    command
        .args(args)
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap()
}

fn dart_format(dart: &Path, root: &Path, rel: &str, text: &str) -> String {
    let mut child = Command::new(dart)
        .args(["format", "--output=show", &format!("--stdin-name={rel}")])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "dart format failed on {rel}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_syntax_error_is_the_first_reason_fmt_gives() {
    let (_dir, root) = project();
    std::fs::write(root.join("lib/broken.dart"), "void main( {\n").unwrap();
    std::fs::write(
        root.join("analysis_options.yaml"),
        "include: package:lints/core.yaml\n",
    )
    .unwrap();
    let output = rasp(&root, None, &["fmt", "lib/broken.dart"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let first = stdout.lines().next().unwrap();
    assert!(first.starts_with("failed lib/broken.dart"), "{stdout}");
    assert!(first.contains("line 1, column "), "{stdout}");
}

#[test]
fn fmt_matches_dart_format() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = project();
    let output = rasp(&root, None, &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let (_expected_dir, expected) = project();
    for (rel, original) in FILES.iter().filter(|(rel, _)| rel.starts_with("lib/")) {
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_ne!(got, *original, "{rel} was reformatted");
        assert_eq!(
            got,
            dart_format(&dart, &expected, rel, original),
            "{rel} differs from dart format"
        );
    }
}

struct Setup {
    version: &'static str,
    page_width: usize,
    trailing_commas: &'static str,
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            collect(&entry, files);
        } else {
            files.push(entry);
        }
    }
}

fn sources() -> Vec<String> {
    let mut files = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/rasp-dart/tests/cases"),
        &mut files,
    );
    let mut sources = Vec::new();
    for file in files {
        let statement = file.extension().is_some_and(|ext| ext == "stmt");
        if !statement && file.extension().is_none_or(|ext| ext != "unit") {
            continue;
        }
        let text = std::fs::read_to_string(&file)
            .unwrap()
            .replace(['\u{2039}', '\u{203a}'], "");
        for case in format!("\n{text}").split("\n>>>").skip(1) {
            let input = case.split_once('\n').map_or("", |(_, rest)| rest);
            let input = input.split("\n<<<").next().unwrap_or_default();
            sources.push(if statement {
                format!("f() async {{ {input}\n}}\n")
            } else {
                format!("{input}\n")
            });
        }
    }
    sources
}

fn write_package(root: &Path, setup: &Setup, sources: &[String]) {
    let config = root.join(".dart_tool");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("package_config.json"),
        format!(
            r#"{{"configVersion":2,"packages":[{{"name":"demo","rootUri":"../","packageUri":"lib/","languageVersion":"{}"}}]}}"#,
            setup.version
        ),
    )
    .unwrap();
    std::fs::write(
        root.join("analysis_options.yaml"),
        format!(
            "formatter:\n  page_width: {}\n  trailing_commas: {}\n",
            setup.page_width, setup.trailing_commas
        ),
    )
    .unwrap();
    std::fs::write(root.join("pubspec.yaml"), "name: demo\n").unwrap();
    std::fs::write(root.join("rasp.toml"), "[limits]\ntimeout = 600\n").unwrap();
    let lib = root.join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    for (index, source) in sources.iter().enumerate() {
        std::fs::write(lib.join(format!("case_{index}.dart")), source).unwrap();
    }
}

fn run_dart_format(dart: &Path, root: &Path, paths: &[String]) {
    let output = Command::new(dart)
        .arg("format")
        .args(paths)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        output.status.code().is_some(),
        "dart format was stopped: {output:?}"
    );
}

const BREAKS_CODE: &[&str] = &["(int value, // comment\nString label) x;"];

fn compare_with_dart(dart: &Path, setup: &Setup, sources: &[String]) -> Vec<String> {
    let ours = tempfile::tempdir().unwrap();
    let theirs = tempfile::tempdir().unwrap();
    write_package(ours.path(), setup, sources);
    write_package(theirs.path(), setup, sources);
    let output = rasp(ours.path(), None, &["fmt", "."]);
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("Scanned"),
        "{output:?}"
    );
    run_dart_format(dart, theirs.path(), &["lib".to_owned()]);
    let read = |root: &Path, rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    let mut different: Vec<(String, &String)> = sources
        .iter()
        .enumerate()
        .map(|(index, source)| (format!("lib/case_{index}.dart"), source))
        .collect();
    for _ in 0..8 {
        different.retain(|(rel, _)| read(ours.path(), rel) != read(theirs.path(), rel));
        if different.is_empty() {
            break;
        }
        let paths: Vec<String> = different.iter().map(|(rel, _)| rel.clone()).collect();
        run_dart_format(dart, theirs.path(), &paths);
    }
    different
        .into_iter()
        .filter(|(_, source)| !BREAKS_CODE.iter().any(|known| source.contains(known)))
        .map(|(rel, source)| {
            format!(
                "language version {}, width {}, source:\n{source}\nrasp:\n{}\ndart format:\n{}\n",
                setup.version,
                setup.page_width,
                read(ours.path(), &rel),
                read(theirs.path(), &rel)
            )
        })
        .collect()
}

fn assert_same_style(setup: &Setup) {
    let Some(dart) = official() else {
        return;
    };
    let sources = sources();
    assert!(sources.len() > 5000, "{} cases", sources.len());
    let different = compare_with_dart(&dart, setup, &sources);
    assert!(
        different.is_empty(),
        "{} files differ\n{}",
        different.len(),
        different.join("\n")
    );
}

#[test]
fn fmt_matches_dart_format_in_the_short_style() {
    assert_same_style(&Setup {
        version: "2.19",
        page_width: 40,
        trailing_commas: "automate",
    });
}

#[test]
fn fmt_matches_dart_format_in_the_last_short_style() {
    assert_same_style(&Setup {
        version: "3.6",
        page_width: 80,
        trailing_commas: "automate",
    });
}

#[test]
fn fmt_matches_dart_format_in_the_first_tall_style() {
    assert_same_style(&Setup {
        version: "3.7",
        page_width: 40,
        trailing_commas: "automate",
    });
}

#[test]
fn fmt_matches_dart_format_with_preserved_trailing_commas() {
    assert_same_style(&Setup {
        version: "3.10",
        page_width: 60,
        trailing_commas: "preserve",
    });
}

#[test]
fn fmt_matches_dart_format_in_the_newest_style() {
    assert_same_style(&Setup {
        version: "3.14",
        page_width: 40,
        trailing_commas: "automate",
    });
}

#[test]
fn fmt_needs_no_dart_sdk() {
    let (_dir, root) = project();
    let output = rasp(&root, None, &["fmt", "--check", "."]);
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        text.contains("lib/main.dart") && text.contains("lib/src/model.dart"),
        "{text}"
    );
}

#[test]
fn fmt_leaves_broken_dart_alone() {
    let (_dir, root) = project();
    let broken = "void main( ){\n  var a = ;\n}\n";
    let path = root.join("lib/broken.dart");
    std::fs::write(&path, broken).unwrap();
    let output = rasp(&root, None, &["fmt", "."]);
    assert_eq!(output.status.code(), Some(2));
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(
        text.contains("lib/broken.dart") && text.contains("line 2, column 11"),
        "{text}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
}

const STUB: &str = "Future<void>  wait() async {\n  List<String> aLongVariableName =\n      await anotherLongObjectName.aLongMethodNameHere();\n}\n";

const OLD: &[(&str, &str)] = &[
    (
        "pubspec.yaml",
        "name: demo\nenvironment:\n  sdk: \">=3.0.0 <4.0.0\"\n",
    ),
    (
        "lib/main.dart",
        "void main( ) {\n  final result = someFunction(argumentNumberOne, argumentNumberTwo,\n      argumentNumberThree, argumentNumberFour);\n}\n",
    ),
    (
        "lib/model.dart",
        "class Model {\n  const Model({required final String name, this.other})  : _name = name;\n  final String _name;\n  final int? other;\n}\n",
    ),
    ("lib/stub/pubspec.yaml", "name: stub\n"),
    ("lib/stub/demo.dart", STUB),
];

#[test]
fn fmt_uses_the_language_version_of_the_pubspec_before_pub_get() {
    let Some(dart) = official() else {
        return;
    };
    let project = |resolved: bool| {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("lib/stub")).unwrap();
        for (rel, text) in OLD {
            std::fs::write(root.join(rel), text).unwrap();
        }
        if resolved {
            std::fs::create_dir_all(root.join(".dart_tool")).unwrap();
            std::fs::write(
                root.join(".dart_tool/package_config.json"),
                "{\"configVersion\":2,\"packages\":[{\"name\":\"demo\",\"rootUri\":\"../\",\"packageUri\":\"lib/\",\"languageVersion\":\"3.0\"}]}",
            )
            .unwrap();
        }
        (dir, root)
    };
    let (_dir, fresh) = project(false);
    let output = rasp(&fresh, None, &["fmt", "lib"]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let (_resolved_dir, resolved) = project(true);
    for (rel, original) in OLD.iter().filter(|(rel, _)| !rel.ends_with("yaml")) {
        let got = std::fs::read_to_string(fresh.join(rel)).unwrap();
        assert_ne!(got, *original, "{rel} was reformatted");
        assert_eq!(
            got,
            dart_format(&dart, &resolved, rel, original),
            "{rel} differs from dart format after dart pub get"
        );
    }
}

fn analyze_findings(dart: &Path, root: &Path) -> BTreeSet<Key> {
    let output = Command::new(dart)
        .args(["analyze", "--format=machine"])
        .current_dir(root)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr).into_owned()
        + &String::from_utf8_lossy(&output.stdout);
    let prefix = root
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_owned();
    text.lines()
        .filter_map(|line| {
            let mut fields = vec![String::new()];
            let mut chars = line.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => fields.last_mut().unwrap().extend(chars.next()),
                    '|' => fields.push(String::new()),
                    _ => fields.last_mut().unwrap().push(c),
                }
            }
            let [_, _, code, file, line, column, _, _] = &fields[..] else {
                return None;
            };
            let rel = file
                .strip_prefix(&prefix)
                .unwrap_or(file)
                .trim_start_matches(['/', '\\'])
                .replace('\\', "/");
            Some((
                rel,
                line.parse().ok()?,
                column.parse().ok()?,
                format!("dart/{}", code.to_ascii_lowercase()),
            ))
        })
        .collect()
}

#[cfg(unix)]
#[test]
fn lint_says_when_dart_analyze_fails() {
    use std::os::unix::fs::PermissionsExt as _;

    let (_dir, root) = project();
    let outside = tempfile::tempdir().unwrap();
    let dart = outside.path().join("dart");
    std::fs::write(
        &dart,
        "#!/bin/sh\n[ \"$1\" = analyze ] || exit 0\necho 'the analysis server crashed' >&2\nexit 255\n",
    )
    .unwrap();
    std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = rasp(&root, Some(&dart), &["lint", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stdout.contains("incomplete") && stderr.contains("the analysis server crashed"),
        "files dart never analyzed are not reported as clean: {stdout}{stderr}"
    );
}

fn rasp_findings(root: &Path, dart: Option<&Path>) -> BTreeSet<Key> {
    let output = rasp(root, dart, &["lint", "--output-format", "json", "."]);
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
fn lint_matches_dart_analyze() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = project();
    let want = analyze_findings(&dart, &root);
    assert!(
        want.iter().any(|k| k.3 == "dart/prefer_single_quotes"),
        "analysis_options applies: {want:?}"
    );
    assert!(
        want.iter().any(|k| k.3 == "dart/invalid_assignment"),
        "errors are reported: {want:?}"
    );
    assert_eq!(rasp_findings(&root, Some(&dart)), want);
}

#[test]
fn lint_fix_matches_dart_fix() {
    let Some(dart) = official() else {
        return;
    };
    let (_expected_dir, expected) = project();
    let status = Command::new(&dart)
        .args(["fix", "--apply"])
        .current_dir(&expected)
        .status()
        .unwrap();
    assert!(status.success(), "dart fix failed");
    let (_dir, root) = project();
    drop(rasp(&root, Some(&dart), &["lint", "--fix", "."]));
    let mut changed = 0;
    for (rel, original) in FILES {
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        changed += usize::from(got != *original);
        assert_eq!(
            got,
            std::fs::read_to_string(expected.join(rel)).unwrap(),
            "{rel} differs from dart fix --apply"
        );
    }
    assert!(changed > 0, "dart fix changed something");
}

const UNRESOLVED_TYPE: &str = "SoundLoadOptions soundLoadOptions = null";

fn write_rules(root: &Path) {
    use std::fmt::Write as _;
    let mut options = String::from("linter:\n  rules:\n");
    for rule in rasp_dart::lint::RULES {
        writeln!(options, "    - {rule}").unwrap();
    }
    std::fs::write(root.join("analysis_options.yaml"), options).unwrap();
    std::fs::write(
        root.join("pubspec.yaml"),
        "name: demo\nenvironment:\n  sdk: ^3.13.0\n",
    )
    .unwrap();
}

fn assert_same_findings(dart: &Path, root: &Path) -> usize {
    let is_known = |key: &Key| {
        key.3
            .strip_prefix("dart/")
            .is_some_and(|rule| rasp_dart::lint::RULES.contains(&rule))
    };
    let all = analyze_findings(dart, root);
    let found = rasp_findings(root, None);
    let broken: BTreeSet<&String> = found
        .iter()
        .filter(|key| key.3 == "dart/syntax_error")
        .map(|key| &key.0)
        .collect();
    let comparable = |keys: &BTreeSet<Key>| -> BTreeSet<Key> {
        keys.iter()
            .filter(|key| is_known(key) && !broken.contains(&key.0))
            .cloned()
            .collect()
    };
    let (want, got) = (comparable(&all), comparable(&found));
    let missing: Vec<_> = want.difference(&got).collect();
    let extra: Vec<_> = got.difference(&want).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing: {missing:#?}\nextra: {extra:#?}"
    );
    want.len()
}

#[test]
fn syntax_rules_match_dart_analyze() {
    let Some(dart) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dart_lint");
    let mut files = Vec::new();
    collect(&fixture.join("lib"), &mut files);
    for file in files {
        let copy = root.join(file.strip_prefix(&fixture).unwrap());
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        _ = std::fs::copy(file, copy).unwrap();
    }
    write_rules(&root);
    let count = assert_same_findings(&dart, &root);
    assert!(count > 500, "{count} findings");
    let found = rasp_findings(&root, None);
    for rule in rasp_dart::lint::RULES {
        assert!(
            found.iter().any(|key| key.3 == format!("dart/{rule}")),
            "{rule} has no example"
        );
    }
}

#[test]
fn syntax_rules_match_dart_analyze_on_the_formatter_cases() {
    let Some(dart) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    for (index, source) in sources().iter().enumerate() {
        if !source.contains(UNRESOLVED_TYPE) {
            std::fs::write(root.join(format!("lib/case_{index}.dart")), source).unwrap();
        }
    }
    write_rules(&root);
    let count = assert_same_findings(&dart, &root);
    assert!(count > 1000, "{count} findings");
}

#[test]
fn rules_that_need_other_files_match_dart_analyze_or_say_so() {
    let Some(dart) = official() else {
        return;
    };
    let cases = include_str!("../crates/rasp-dart/tests/names.txt");
    let mut count = 0;
    for case in cases.split("=== ").skip(1) {
        let (head, body) = case.split_once('\n').unwrap();
        let rule = head.split(" | ").next().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write_rules(&root);
        std::fs::write(
            root.join("analysis_options.yaml"),
            format!("linter:\n  rules: [{rule}]\n"),
        )
        .unwrap();
        for file in body.split("--- ").skip(1) {
            let (path, source) = file.split_once('\n').unwrap();
            let source = source.split(">>> ").next().unwrap();
            let source = source.split("???").next().unwrap();
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        let of_rule = |keys: BTreeSet<Key>| -> BTreeSet<Key> {
            keys.into_iter()
                .filter(|key| key.3 == format!("dart/{rule}"))
                .collect()
        };
        let want = of_rule(analyze_findings(&dart, &root));
        let found = of_rule(rasp_findings(&root, None));
        assert!(
            found == want || body.contains("\n???\n") && found.is_subset(&want),
            "{head}\nwant: {want:#?}\nfound: {found:#?}"
        );
        count += want.len();
    }
    assert!(count > 20, "{count} findings");
}

#[test]
fn lint_uses_the_syntax_rules_without_a_dart_sdk() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dart_lint");
    let output = rasp(
        &fixture,
        None,
        &["lint", "--no-cache", "lib/src/statements.dart"],
    );
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(
        text.contains(
            "warning: the Dart SDK is not installed, so Dart files were only checked with the \
             syntax rules built into rasp; install it or set RASP_DART"
        ),
        "{text}"
    );
    assert!(
        text.contains("dart/curly_braces_in_flow_control_structures"),
        "{text}"
    );
}

#[test]
fn syntax_rules_check_files_outside_a_package() {
    let Some(dart) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write_rules(&root);
    std::fs::remove_file(root.join("pubspec.yaml")).unwrap();
    std::fs::create_dir_all(root.join("tips/map + set")).unwrap();
    std::fs::write(
        root.join("tips/map + set/main.dart"),
        "void main() {\n  if (1 == 2) return;\n  new List.filled(1, 2);\n}\n",
    )
    .unwrap();
    assert!(assert_same_findings(&dart, &root) > 0);
}

const NESTED: &[(&str, &str)] = &[
    ("pubspec.yaml", "name: demo\nenvironment:\n  sdk: ^3.10.0\n"),
    ("lib/main.dart", "void main() {\n  int count = 1;\n}\n"),
    (
        "example/pubspec.yaml",
        "name: example\nenvironment:\n  sdk: ^3.10.0\n",
    ),
    (
        "example/lib/main.dart",
        "void main() {\n  int count = 1;\n}\n",
    ),
    (
        "plugins/camera/pubspec.yaml",
        "name: camera\nenvironment:\n  sdk: ^3.10.0\n",
    ),
    (
        "plugins/camera/lib/main.dart",
        "void main() {\n  int count = 1;\n}\n",
    ),
];

fn unused_variables(dart: &Path, files: &[(&str, &str)]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = rasp(&root, Some(dart), &["lint", "--output-format", "json", "."]);
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            assert_eq!(d["rule"], "dart/unused_local_variable");
            d["path"].as_str().unwrap().to_owned()
        })
        .collect()
}

#[test]
fn lint_reports_a_nested_package_once() {
    let Some(dart) = official() else {
        return;
    };
    assert_eq!(
        unused_variables(&dart, NESTED),
        [
            "example/lib/main.dart",
            "lib/main.dart",
            "plugins/camera/lib/main.dart",
        ]
    );
}

#[test]
fn lint_checks_files_outside_a_package() {
    let Some(dart) = official() else {
        return;
    };
    let unused = "void main() {\n  int count = 1;\n}\n";
    assert_eq!(
        unused_variables(
            &dart,
            &[
                ("tips/map + set/main.dart", unused),
                (
                    "app/pubspec.yaml",
                    "name: app\nenvironment:\n  sdk: ^3.10.0\n"
                ),
                ("app/lib/main.dart", unused),
            ],
        ),
        ["app/lib/main.dart", "tips/map + set/main.dart"]
    );
}

const EXCLUDED: &[(&str, &str)] = &[
    ("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.10.0\n"),
    (
        "analysis_options.yaml",
        "analyzer:\n  exclude:\n    - vendored/**\n    - \"**/*.g.dart\"\nlinter:\n  rules:\n    - unnecessary_new\n",
    ),
    ("lib/main.dart", "Object made() => new Object();\n"),
    ("lib/model.g.dart", "Object made() => new Object();\n"),
    (
        "vendored/camera/pubspec.yaml",
        "name: camera\nenvironment:\n  sdk: ^3.10.0\n",
    ),
    (
        "vendored/camera/analysis_options.yaml",
        "linter:\n  rules:\n    - unnecessary_new\n",
    ),
    (
        "vendored/camera/lib/main.dart",
        "Object made() => new Object();\n",
    ),
    (
        "example/pubspec.yaml",
        "name: example\nenvironment:\n  sdk: ^3.10.0\n",
    ),
    (
        "example/analysis_options.yaml",
        "linter:\n  rules:\n    - unnecessary_new\n",
    ),
    ("example/lib/main.dart", "Object made() => new Object();\n"),
    (
        "example/lib/model.g.dart",
        "Object made() => new Object();\n",
    ),
];

#[test]
fn an_outer_exclude_applies_to_nested_packages() {
    let Some(dart) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in EXCLUDED {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let want = analyze_findings(&dart, &root);
    assert!(
        want.iter()
            .map(|key| key.0.as_str())
            .eq(["example/lib/main.dart", "lib/main.dart"]),
        "{want:?}"
    );
    assert_eq!(rasp_findings(&root, Some(&dart)), want);
    assert_eq!(rasp_findings(&root, None), want);
    drop(rasp(&root, Some(&dart), &["lint", "--fix", "."]));
    for (rel, text) in EXCLUDED {
        let changed = std::fs::read_to_string(root.join(rel)).unwrap() != *text;
        assert_eq!(changed, want.iter().any(|key| key.0 == *rel), "{rel}");
    }
}

#[cfg(unix)]
#[test]
fn packages_that_share_analyzer_plugins_are_analyzed_together() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let shared = root.join("shared");
    for (rel, text) in [
        (
            "shared/analysis_options.yaml",
            "plugins:\n  house_lints:\n    path: house_lints\n",
        ),
        ("shared/one/pubspec.yaml", "name: one\n"),
        ("shared/one/lib/one.dart", "void one() {}\n"),
        ("shared/two/pubspec.yaml", "name: two\n"),
        ("shared/two/lib/two.dart", "void two() {}\n"),
        ("alone/pubspec.yaml", "name: alone\n"),
        ("alone/lib/alone.dart", "void alone() {}\n"),
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let tools = tempfile::tempdir().unwrap();
    let dart = tools.path().join("dart");
    let log = tools.path().join("log");
    std::fs::write(
        &dart,
        format!("#!/bin/sh\necho \"$@\" >> '{}'\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
    drop(rasp(&root, Some(&dart), &["lint", "--no-cache", "."]));
    let runs = std::fs::read_to_string(&log).unwrap();
    assert_eq!(
        runs.lines()
            .filter(|line| line.starts_with("analyze"))
            .collect::<Vec<_>>(),
        [format!(
            "analyze --format=machine {} {}",
            root.join("alone").display(),
            shared.display()
        )]
    );
}

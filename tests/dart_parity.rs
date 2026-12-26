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

#[test]
fn fmt_of_many_files_matches_dart_format() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = project();
    let (_expected_dir, expected) = project();
    let names: Vec<String> = (0..80)
        .map(|index| format!("lib/part{}/f{index}.dart", index % 3))
        .collect();
    for (index, name) in names.iter().enumerate() {
        for root in [&root, &expected] {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = format!(
                "void  f{index}( ) {{ print(\"aaaaaaaaaaaaaaaaaaaa\", \"é😀 {index}\"); }}\n"
            );
            std::fs::write(path, text).unwrap();
        }
    }
    let output = rasp(&root, None, &["fmt", "lib"]);
    assert!(output.status.success(), "{output:?}");
    let official = Command::new(&dart)
        .args(["format", "--language-version=3.10", "lib"])
        .current_dir(&expected)
        .output()
        .unwrap();
    assert!(official.status.success(), "{official:?}");
    for name in &names {
        assert_eq!(
            std::fs::read_to_string(root.join(name)).unwrap(),
            std::fs::read_to_string(expected.join(name)).unwrap(),
            "{name}"
        );
    }
}

const FIXABLE: &[(&str, &str)] = &[
    (
        "app/pubspec.yaml",
        "name: demo\nenvironment:\n  sdk: ^3.0.0\n",
    ),
    (
        "app/analysis_options.yaml",
        "analyzer:\n  exclude: [gen/**]\nlinter:\n  rules: [depend_on_referenced_packages, prefer_single_quotes, prefer_final_locals, prefer_const_constructors, unnecessary_new, unnecessary_this]\n",
    ),
    (
        "app/lib/a.dart",
        "import \"package:path/path.dart\" as p;\nimport 'dart:io';\nclass A {\n  const A();\n  int x() {\n    var s = \"é😀 a\";\n    print(s);\n    print(\"b\");\n    return this.y();\n  }\n\n  int y() => 1;\n}\n\nA f() {\n  var a = new A();\n  print(p.join(\"a\", \"b\"));\n  return a;\n}\n",
    ),
    (
        "app/lib/b.dart",
        "void g() {\r\n  print(\"a\");\r\n  var x = 1;\r\n  print(x);\r\n}\r\n",
    ),
    ("app/lib/bom.dart", "\u{feff}final String a = \"a\";\n"),
    ("app/lib/same.dart", "void h() {}\n"),
    ("app/gen/c.dart", "void c() {\n  print(\"a\");\n}\n"),
    (
        "path/pubspec.yaml",
        "name: path\nenvironment:\n  sdk: ^3.0.0\n",
    ),
    (
        "path/lib/path.dart",
        "String join(String a, String b) => a + b;\n",
    ),
    (
        "app/.dart_tool/package_config.json",
        r#"{"configVersion":2,"packages":[{"name":"path","rootUri":"../../path","packageUri":"lib/","languageVersion":"3.0"},{"name":"demo","rootUri":"../","packageUri":"lib/","languageVersion":"3.0"}]}"#,
    ),
];

#[test]
fn lint_fix_matches_dart_fix_with_a_dependency_and_an_excluded_file() {
    let Some(dart) = official() else {
        return;
    };
    let write = |files: &[(&str, &str)]| {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for (rel, text) in files {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        (dir, root)
    };
    let read = |root: &Path| -> Vec<(&str, String)> {
        FIXABLE
            .iter()
            .map(|(rel, _)| (*rel, std::fs::read_to_string(root.join(rel)).unwrap()))
            .collect()
    };
    let (_dir, root) = write(FIXABLE);
    let (_expected_dir, expected) = write(FIXABLE);
    let output = Command::new(&dart)
        .args(["fix", "--apply"])
        .current_dir(expected.join("app"))
        .output()
        .unwrap();
    assert!(output.status.success(), "dart fix failed");
    let output = rasp(&root.join("app"), Some(&dart), &["lint", "--fix", "."]);
    let said = String::from_utf8_lossy(&output.stdout);
    let (got, mut expected) = (read(&root), read(&expected));
    for (rel, text) in &mut expected {
        if *rel == "app/pubspec.yaml" {
            FIXABLE[0].1.clone_into(text);
        }
        if *rel == "app/lib/bom.dart" && !text.starts_with('\u{feff}') {
            text.insert(0, '\u{feff}');
        }
    }
    assert_eq!(got, expected, "{said}");
    for (before, after) in FIXABLE.iter().zip(&got).take(5).skip(2) {
        assert_ne!(before.1, after.1, "{} has something to fix", before.0);
    }

    let (_dir, root) = write(FIXABLE);
    drop(rasp(
        &root,
        Some(&dart),
        &["lint", "--fix", "app/lib/b.dart"],
    ));
    for ((rel, before), now) in FIXABLE.iter().zip(read(&root)) {
        assert_eq!(now.1 == *before, *rel != "app/lib/b.dart", "{rel}");
    }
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
fn lint_reports_what_is_wrong_in_the_pubspec_and_the_analysis_options() {
    let Some(dart) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in [
        (
            "pubspec.yaml",
            "name: demo\nenvironment:\n  sdk: ^3.10.0\ndependencies:\n  other:\n    path: ../missing\n",
        ),
        (
            "analysis_options.yaml",
            "analyzer:\n  nonsense: true\nlinter:\n  rules:\n    - no_such_rule\n",
        ),
        ("lib/main.dart", "void main() {}\n"),
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let want = analyze_findings(&dart, &root);
    assert_eq!(want.len(), 3, "{want:?}");
    assert_eq!(rasp_findings(&root, Some(&dart)), want);
    std::fs::create_dir_all(root.join("example/lib")).unwrap();
    std::fs::write(
        root.join("example/pubspec.yaml"),
        "name: example\nenvironment:\n  sdk: ^3.10.0\n",
    )
    .unwrap();
    std::fs::write(
        root.join("example/lib/main.dart"),
        "void main() {\n  int unused = 1;\n}\n",
    )
    .unwrap();
    let want = analyze_findings(&dart, &root);
    assert!(want.len() > 3, "{want:?}");
    assert_eq!(rasp_findings(&root, Some(&dart)), want);
}

#[cfg(unix)]
#[test]
fn lint_analyzes_a_package_once_with_the_packages_inside_it() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let pubspec = "name: demo\nenvironment:\n  sdk: ^3.10.0\n";
    for (rel, text) in [
        ("pubspec.yaml", pubspec),
        ("bin/tool/run.dart", ""),
        ("packages/shared.dart", ""),
        ("packages/one/pubspec.yaml", pubspec),
        ("packages/one/lib/src/one.dart", ""),
        ("packages/one/test/one.dart", ""),
        (
            "fake-dart",
            "#!/bin/sh\nshift 2\nprintf '%s\\n' \"$@\" >> \"$PWD/asked\"\n",
        ),
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let fake = root.join("fake-dart");
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    drop(rasp(&root, Some(&fake), &["lint", "."]));
    let asked = std::fs::read_to_string(root.join("asked")).unwrap();
    let asked: Vec<&str> = asked
        .lines()
        .map(|line| {
            line.strip_prefix(root.to_str().unwrap())
                .unwrap()
                .trim_start_matches('/')
        })
        .collect();
    assert_eq!(asked, [""]);
}

#[test]
fn lint_fix_of_the_pubspec_leaves_the_code_alone() {
    let Some(dart) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let pubspec = "name: demo\nenvironment:\n  sdk: ^3.10.0\n";
    let options = "linter:\n  rules:\n    - unnecessary_new\n";
    let code = "Object made() => new Object();\n";
    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::write(root.join("pubspec.yaml"), pubspec).unwrap();
    std::fs::write(root.join("analysis_options.yaml"), options).unwrap();
    std::fs::write(root.join("lib/main.dart"), code).unwrap();
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    for given in ["pubspec.yaml", "analysis_options.yaml"] {
        let output = rasp(&root, Some(&dart), &["lint", "--fix", given]);
        assert!(output.status.success(), "{given}: {output:?}");
        assert_eq!(read("lib/main.dart"), code, "{given}");
        assert_eq!(read("pubspec.yaml"), pubspec, "{given}");
        assert_eq!(read("analysis_options.yaml"), options, "{given}");
    }
    drop(rasp(&root, Some(&dart), &["lint", "--fix", "."]));
    assert_eq!(read("lib/main.dart"), code.replace("new ", ""));
}

#[cfg(unix)]
#[test]
fn a_fix_of_a_pubspec_alone_leaves_the_dart_files_of_the_package_alone() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_dir, root) = project();
    let tools = tempfile::tempdir().unwrap();
    let fake = tools.path().join("dart");
    let log = tools.path().join("asked");
    std::fs::write(
        &fake,
        format!("#!/bin/sh\necho \"$*\" >> '{}'\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let asked = |paths: &[&str]| {
        if log.exists() {
            std::fs::remove_file(&log).unwrap();
        }
        let args: Vec<&str> = ["lint", "--fix"]
            .into_iter()
            .chain(paths.iter().copied())
            .collect();
        drop(rasp(&root, Some(&fake), &args));
        std::fs::read_to_string(&log).unwrap()
    };
    let alone = asked(&["pubspec.yaml", "analysis_options.yaml"]);
    assert!(
        alone.contains("analyze") && !alone.contains("language-server"),
        "{alone}"
    );
    let all = asked(&["."]);
    assert_eq!(all.matches("language-server").count(), 1, "{all}");
}

#[test]
fn a_pubspec_alone_is_named_as_unchecked_without_a_dart_sdk() {
    let (_dir, root) = project();
    let missing = root.join("no-such-folder");
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "pubspec.yaml"])
        .current_dir(&root)
        .env("PATH", &missing)
        .env_remove("RASP_DART")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("the Dart SDK is not installed"), "{stderr}");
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

const UNRESOLVED: &[&str] = &[
    "SoundLoadOptions soundLoadOptions = null",
    "extends StatelessWidget",
    "package:test/test.dart",
    "return Result.error(err, stack);",
];
const MISSING_IN: usize = 100;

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
    std::fs::create_dir_all(root.join(".dart_tool")).unwrap();
    std::fs::write(
        root.join(".dart_tool/package_config.json"),
        r#"{"configVersion":2,"packages":[
            {"name":"demo","rootUri":"../","packageUri":"lib/","languageVersion":"3.13"},
            {"name":"other","rootUri":"../other/","packageUri":"lib/","languageVersion":"3.13"}
        ]}"#,
    )
    .unwrap();
}

fn unchecked_rules(root: &Path) -> BTreeSet<String> {
    let output = rasp(root, None, &["lint", "."]);
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    text.split("some places in Dart files were not checked with ")
        .skip(1)
        .filter_map(|rest| rest.split_once(", because"))
        .flat_map(|(rules, _)| rules.split([',', ' ']))
        .map(|rule| format!("dart/{}", rule.trim_matches('`')))
        .collect()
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
    let named = unchecked_rules(root);
    let missing: Vec<_> = want.difference(&got).collect();
    let extra: Vec<_> = got.difference(&want).collect();
    assert!(
        missing.len() * MISSING_IN <= want.len()
            && missing.iter().all(|key| named.contains(&key.3))
            && extra.is_empty(),
        "{} of {} missing: {missing:#?}\nextra: {extra:#?}",
        missing.len(),
        want.len()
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
        if !UNRESOLVED.iter().any(|text| source.contains(text)) {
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
            let ends = ["\n>>> ", "\n???\n"];
            let ends = ends.iter().filter_map(|end| source.find(end));
            let end = ends.min().map_or(source.len(), |end| end + 1);
            let source = source.get(..end).unwrap();
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source.replace("<BOM>", "\u{feff}")).unwrap();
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
            "rasp: the Dart SDK is not installed, so dart analyze only ran the rules that need no \
             types on 1 file; install it or set RASP_DART"
        ),
        "{text}"
    );
    assert!(
        text.contains("dart/curly_braces_in_flow_control_structures"),
        "{text}"
    );
}

#[test]
fn fixes_without_a_dart_sdk_and_skips_a_file_that_is_not_text() {
    let (_dir, root) = project();
    let source = "Object made() => new Object();\n";
    std::fs::write(root.join("lib/latin.dart"), b"var a = 1; // \xff\n").unwrap();
    let locked = root.join("lib/locked.dart");
    std::fs::write(&locked, source).unwrap();
    let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&locked, permissions).unwrap();
    let is_locked = std::fs::OpenOptions::new()
        .write(true)
        .open(&locked)
        .is_err();
    let output = rasp(&root, None, &["lint", "--fix", "."]);
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{text}");
    assert!(
        text.contains("incomplete: the Dart SDK is not installed"),
        "{text}"
    );
    assert!(text.contains("1 not UTF-8 text"), "{text}");
    if is_locked {
        assert!(text.contains("could not save every fix"), "{text}");
        assert_eq!(std::fs::read_to_string(&locked).unwrap(), source);
    }
    let main = std::fs::read_to_string(root.join("lib/main.dart")).unwrap();
    assert!(!main.contains("new "), "{main}");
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
    std::fs::remove_dir_all(root.join(".dart_tool")).unwrap();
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

#[test]
fn an_outer_exclude_ends_at_a_package_with_its_own_packages_and_options() {
    let Some(dart) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let rules = "linter:\n  rules:\n    - unnecessary_new\n";
    let excluding = format!("analyzer:\n  exclude:\n    - parts/**/*.dart\n    - gone/**\n{rules}");
    for (folder, options, is_resolved) in [
        ("", Some(excluding.as_str()), true),
        ("parts/own", Some(rules), true),
        ("parts/bare", None, true),
        ("parts/unresolved", Some(rules), false),
        ("gone/own", Some(rules), true),
    ] {
        let folder = root.join(folder);
        let write = |name: &str, text: &str| {
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("pubspec.yaml", "name: a\nenvironment:\n  sdk: ^3.10.0\n");
        write("lib/main.dart", "Object made() => new Object();\n");
        if let Some(options) = options {
            write("analysis_options.yaml", options);
        }
        if is_resolved {
            write(
                ".dart_tool/package_config.json",
                r#"{"configVersion":2,"packages":[{"name":"a","rootUri":"../","packageUri":"lib/","languageVersion":"3.10"}]}"#,
            );
        }
    }
    let want = analyze_findings(&dart, &root);
    assert!(
        want.iter()
            .map(|key| key.0.as_str())
            .eq(["lib/main.dart", "parts/own/lib/main.dart"]),
        "{want:?}"
    );
    assert_eq!(rasp_findings(&root, Some(&dart)), want);
    assert_eq!(rasp_findings(&root, None), want);
    drop(rasp(&root, Some(&dart), &["lint", "--fix", "."]));
    assert_eq!(rasp_findings(&root, None), BTreeSet::new());
}

#[cfg(unix)]
#[test]
fn packages_that_share_analyzer_plugins_have_a_run_of_their_own() {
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
        ("other/analysis_options.yaml", "plugins:\n  other: any\n"),
        ("other/pubspec.yaml", "name: other\n"),
        ("other/lib/other.dart", "void other() {}\n"),
        ("zone/pubspec.yaml", "name: zone\n"),
        ("zone/lib/zone.dart", "void zone() {}\n"),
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
        [
            format!(
                "{} {}",
                root.join("alone").display(),
                root.join("zone").display()
            ),
            root.join("other").display().to_string(),
            shared.display().to_string(),
        ]
        .map(|folders| format!("analyze --format=machine {folders}"))
    );
}

#[test]
fn a_project_without_its_packages_gets_a_notice_instead_of_an_error() {
    let Some(dart) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    for (rel, text) in [
        (
            "pubspec.yaml",
            "name: demo\nenvironment:\n  sdk: ^3.0.0\ndev_dependencies:\n  lints: ^6.0.0\n",
        ),
        (
            "analysis_options.yaml",
            "include: package:lints/recommended.yaml\n",
        ),
        ("lib/b.dart", "int one() => 1;\n"),
    ] {
        std::fs::write(root.join(rel), text).unwrap();
    }
    for given in [".", "lib", "lib/b.dart"] {
        let output = rasp(&root, Some(&dart), &["lint", "--no-cache", given]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{given}: {stderr}");
        assert!(
            stderr.contains("analysis_options.yaml includes the rules of a package")
                && stderr.contains("`dart pub get`"),
            "{given}: {stderr}"
        );
    }
    std::fs::create_dir_all(root.join("a/lib")).unwrap();
    for name in ["pubspec.yaml", "analysis_options.yaml", "lib/b.dart"] {
        _ = std::fs::copy(root.join(name), root.join("a").join(name)).unwrap();
    }
    let output = rasp(&root, Some(&dart), &["lint", "--no-cache", "lib"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("warning: analysis_options.yaml includes")
            && !stderr.contains("a/analysis_options.yaml"),
        "{stderr}"
    );
    std::fs::remove_dir_all(root.join("a")).unwrap();
    std::fs::write(
        root.join("analysis_options.yaml"),
        "include: missing/file.yaml\n",
    )
    .unwrap();
    assert!(
        rasp_findings(&root, Some(&dart))
            .iter()
            .any(|key| key.0 == "analysis_options.yaml"),
        "a missing local file is still an error"
    );
}

fn demo(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

const PUBSPEC: &str = "name: demo\nenvironment:\n  sdk: ^3.10.0\n";

#[test]
fn lint_fix_leaves_the_pubspec_alone() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = demo(&[
        ("pubspec.yaml", PUBSPEC),
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - depend_on_referenced_packages\n    - unnecessary_new\n",
        ),
        (
            ".dart_tool/package_config.json",
            r#"{"configVersion":2,"packages":[{"name":"other","rootUri":"../other","packageUri":"lib/","languageVersion":"3.10"},{"name":"demo","rootUri":"../","packageUri":"lib/","languageVersion":"3.10"}]}"#,
        ),
        (
            "other/pubspec.yaml",
            "name: other\nenvironment:\n  sdk: ^3.10.0\n",
        ),
        ("other/lib/other.dart", "int other = 1;\n"),
        (
            "lib/main.dart",
            "import 'package:other/other.dart';\n\nObject made() => new Object();\nvoid main() => print(other);\n",
        ),
    ]);
    drop(rasp(&root, Some(&dart), &["lint", "--fix", "."]));
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("pubspec.yaml"), PUBSPEC);
    assert!(!read("lib/main.dart").contains("new "));
}

#[test]
fn lint_fix_reaches_files_outside_a_package() {
    let Some(dart) = official() else {
        return;
    };
    let untidy = "Object made() => new Object();\n";
    let (_dir, root) = demo(&[
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - unnecessary_new\n",
        ),
        ("tips/map + set/main.dart", untidy),
        ("app/pubspec.yaml", PUBSPEC),
        ("app/lib/main.dart", untidy),
    ]);
    let output = rasp(&root, Some(&dart), &["lint", "--fix", "."]);
    for rel in ["tips/map + set/main.dart", "app/lib/main.dart"] {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_eq!(text, "Object made() => Object();\n", "{output:?}");
    }
}

#[test]
fn lint_fix_keeps_a_part_and_its_library_together() {
    let Some(dart) = official() else {
        return;
    };
    let part = "part of 'library.dart';\n\nvoid f() {\n  var x = make();\n  print(x);\n}\n";
    let old = "Object made() => new Object();\n";
    for own_fix in ["", "\nObject made() => new Object();\n"] {
        let library = format!("import 'b.dart';\n\npart 'part.dart';\n{own_fix}");
        let files = [
            ("pubspec.yaml", PUBSPEC),
            (
                "analysis_options.yaml",
                "linter:\n  rules:\n    - always_specify_types\n    - unnecessary_new\n",
            ),
            ("lib/library.dart", &library),
            ("lib/part.dart", part),
            ("lib/b.dart", "import 'c.dart';\n\nC make() => C();\n"),
            ("lib/c.dart", "class C {}\n"),
            ("lib/old.dart", old),
        ];
        for asked in ["lib/part.dart", "lib/library.dart"] {
            let (_dir, root) = demo(&files);
            let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
            let output = rasp(
                &root,
                Some(&dart),
                &["lint", "--fix", asked, "lib/old.dart"],
            );
            let said = String::from_utf8_lossy(&output.stderr);
            assert!(said.contains(&format!("{asked} was not fixed")), "{said}");
            let other = if asked == "lib/part.dart" {
                ("lib/library.dart", library.as_str())
            } else {
                ("lib/part.dart", part)
            };
            assert_eq!(read(other.0), other.1);
            assert!(!read("lib/library.dart").contains("c.dart"));
            assert!(read("lib/part.dart").contains("var x"));
            assert_ne!(read("lib/old.dart"), old);
        }
        let (_dir, root) = demo(&files);
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        drop(rasp(&root, Some(&dart), &["lint", "--fix", "."]));
        assert!(read("lib/library.dart").contains("import 'c.dart';"));
        assert!(read("lib/part.dart").contains("C x = make()"));
    }
}

#[test]
fn lint_fix_leaves_a_listed_file_and_what_belongs_to_it_alone() {
    let Some(dart) = official() else {
        return;
    };
    let part = "part of 'library.dart';\n\nvoid f() {\n  var x = make();\n  print(x);\n}\n";
    let library = "import 'b.dart';\n\npart 'part.dart';\n";
    let old = "Object made() => new Object();\n";
    let hex = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    for name in ["part.dart", "library.dart"] {
        let list = format!("{hex}  {name}\n{hex}  listed.dart\n");
        let (_dir, root) = demo(&[
            ("pubspec.yaml", PUBSPEC),
            (
                "analysis_options.yaml",
                "linter:\n  rules:\n    - always_specify_types\n    - unnecessary_new\n",
            ),
            ("lib/library.dart", library),
            ("lib/part.dart", part),
            ("lib/b.dart", "import 'c.dart';\n\nC make() => C();\n"),
            ("lib/c.dart", "class C {}\n"),
            ("lib/old.dart", old),
            ("lib/listed.dart", old),
            ("lib/SHA256SUMS", &list),
        ]);
        let output = rasp(&root, Some(&dart), &["lint", "--fix", "."]);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        assert_ne!(read("lib/old.dart"), old, "{said}");
        assert_eq!(read("lib/listed.dart"), old, "{said}");
        assert_eq!(read("lib/library.dart"), library, "{said}");
        assert_eq!(read("lib/part.dart"), part, "{said}");
        assert_ne!(output.status.code(), Some(0), "{said}");
        assert!(said.contains("lib/listed.dart"), "{said}");
    }
}

#[test]
fn lint_fix_asks_for_the_packages_that_a_fix_depends_on() {
    let Some(dart) = official() else {
        return;
    };
    let source = "import 'package:flutter/material.dart';\n\nfinal Color? shade = Colors.red;\nObject made() => new Object();\n";
    let options = "linter:\n  rules:\n    - unnecessary_new\n";
    for (dependency, wanted) in [
        ("flutter:\n    sdk: flutter", "flutter pub get"),
        ("path: any", "dart pub get"),
    ] {
        let pubspec = format!("{PUBSPEC}dependencies:\n  {dependency}\n");
        let (_dir, root) = demo(&[
            ("app/pubspec.yaml", &pubspec),
            ("app/analysis_options.yaml", options),
            ("app/lib/main.dart", source),
            ("tool/pubspec.yaml", PUBSPEC),
            ("tool/analysis_options.yaml", options),
            ("tool/lib/tool.dart", "Object made() => new Object();\n"),
        ]);
        let output = rasp(&root, Some(&dart), &["lint", "--fix", "."]);
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(
            said.contains(&format!("run `{wanted}` first in app")),
            "{said}"
        );
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        assert_eq!(read("app/lib/main.dart"), source);
        assert_eq!(read("tool/lib/tool.dart"), "Object made() => Object();\n");
    }
}

#[test]
fn lint_fix_names_every_package_that_is_not_ready() {
    let Some(dart) = official() else {
        return;
    };
    let source = "Object made() => new Object();\n";
    let config = r#"{"configVersion":2,"packages":[{"name":"demo","rootUri":"../","packageUri":"lib/"},{"name":"member","rootUri":"../member/","packageUri":"lib/"}]}"#;
    let named = |name: &str, dependency: &str| {
        let pubspec = PUBSPEC.replace("demo", name);
        format!("{pubspec}dependencies:\n  {dependency}\n")
    };
    let (_dir, root) = demo(&[
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - unnecessary_new\n",
        ),
        ("pubspec.yaml", &named("demo", "path: any")),
        (".dart_tool/package_config.json", config),
        ("lib/main.dart", source),
        ("member/pubspec.yaml", &named("member", "path: any")),
        ("member/lib/main.dart", source),
        ("example/pubspec.yaml", &named("example", "path: any")),
        ("example/lib/main.dart", source),
        (
            "app/pubspec.yaml",
            &named("app", "flutter:\n    sdk: flutter"),
        ),
        ("app/lib/main.dart", source),
    ]);
    let output = rasp(&root, Some(&dart), &["lint", "--fix", "."]);
    let said = String::from_utf8_lossy(&output.stderr);
    for wanted in [
        "run `dart pub get` first in example:",
        "run `flutter pub get` first in app:",
    ] {
        assert!(said.contains(wanted), "{said}");
    }
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(!shown.contains("could not run"), "{shown}");
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    for ready in ["lib/main.dart", "member/lib/main.dart"] {
        assert_eq!(read(ready), "Object made() => Object();\n", "{ready}");
    }
    for unready in ["example/lib/main.dart", "app/lib/main.dart"] {
        assert_eq!(read(unready), source, "{unready}");
    }
}

#[test]
fn lint_fix_leaves_text_that_is_not_utf8_alone_and_fixes_the_rest() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = demo(&[
        ("pubspec.yaml", PUBSPEC),
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - unnecessary_new\n",
        ),
        (
            "lib/wide \u{e9}.dart",
            "// \u{1f600}\u{1f468}\u{200d}\u{1f469}\r\nObject a = new Object();\r\nObject b = new Object();",
        ),
    ]);
    let broken = b"Object made() => new Object(); // \xff\xfe\n";
    std::fs::write(root.join("lib/latin.dart"), broken).unwrap();
    drop(rasp(&root, Some(&dart), &["lint", "--fix", "."]));
    assert_eq!(std::fs::read(root.join("lib/latin.dart")).unwrap(), broken);
    assert_eq!(
        std::fs::read_to_string(root.join("lib/wide \u{e9}.dart")).unwrap(),
        "// \u{1f600}\u{1f468}\u{200d}\u{1f469}\r\nObject a = Object();\r\nObject b = Object();"
    );
}

#[cfg(unix)]
#[test]
fn a_dart_server_that_dies_or_hangs_changes_nothing() {
    use std::os::unix::fs::PermissionsExt as _;

    let source = "Object made() => new Object();\n";
    for (server, limit, reason) in [
        ("exit 3", 60, "ended before it answered"),
        ("sleep 300 & exit 3", 60, "ended before it answered"),
        (
            "setsid sleep 300 > /dev/null & exit 3",
            60,
            "ended before it answered",
        ),
        (
            "read -r line; echo '{\"id\":\"1\"}'; echo oops >&2; exit 0",
            60,
            "oops",
        ),
        (
            "read -r line; echo 'not json'; sleep 300",
            4,
            "timed out after 4s",
        ),
        (
            "read -r line; echo '{\"id\":\"1\",\"error\":{\"message\":\"no such request\"}}'; sleep 300",
            60,
            "no such request",
        ),
    ] {
        let limits = format!("[limits]\ntimeout = {limit}\n");
        let (_dir, root) = demo(&[
            ("pubspec.yaml", PUBSPEC),
            ("lib/main.dart", source),
            ("rasp.toml", &limits),
        ]);
        let outside = tempfile::tempdir().unwrap();
        let dart = outside.path().join("dart");
        std::fs::write(
            &dart,
            format!("#!/bin/sh\n[ \"$1\" = language-server ] || exit 0\n{server}\n"),
        )
        .unwrap();
        std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = std::time::Instant::now();
        let output = rasp(&root, Some(&dart), &["lint", "--fix", "."]);
        assert!(started.elapsed().as_secs() < 300, "{server}");
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(
            said.contains("could not fix its files") && said.contains(reason),
            "{server}: {said}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("lib/main.dart")).unwrap(),
            source
        );
    }
}

#[cfg(unix)]
#[test]
fn a_dart_server_that_hangs_is_not_asked_again_for_every_package() {
    use std::os::unix::fs::PermissionsExt as _;

    let source = "Object made() => new Object();\n";
    let packages: Vec<(String, String)> = (0..8)
        .map(|n| (format!("p{n}/pubspec.yaml"), format!("p{n}/lib/a.dart")))
        .collect();
    let mut files = vec![("rasp.toml", "[limits]\ntimeout = 1\n")];
    for (pubspec, lib) in &packages {
        files.extend([(pubspec.as_str(), PUBSPEC), (lib.as_str(), source)]);
    }
    let (_dir, root) = demo(&files);
    let outside = tempfile::tempdir().unwrap();
    let dart = outside.path().join("dart");
    let asked = outside.path().join("asked");
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = language-server ] || exit 0\necho >> {}\nsleep 60\n",
        asked.display()
    );
    std::fs::write(&dart, script).unwrap();
    std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = rasp(&root, Some(&dart), &["lint", "--fix", "."]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("dart fix failed in p0 and 7 more packages: dart timed out"),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(asked).unwrap(), "\n");
}

#[test]
fn rules_of_a_package_that_is_not_installed_give_a_warning_and_no_error() {
    let Some(dart) = official() else {
        return;
    };
    let pubspec = "name: demo\nenvironment:\n  sdk: ^3.0.0\ndev_dependencies:\n  lints: ^6.0.0\n";
    let include = "include: package:lints/recommended.yaml\n";
    let (_dir, root) = demo(&[
        ("pubspec.yaml", pubspec),
        ("analysis_options.yaml", include),
        ("lib/b.dart", "int one() => 1;\n"),
    ]);
    let output = rasp(&root, Some(&dart), &["lint", "--no-cache", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{output:?}");
    assert!(
        stderr.contains("analysis_options.yaml includes the rules of a package")
            && stderr.contains("`dart pub get`"),
        "{stderr}"
    );
    for (name, text) in [
        (
            "rasp.toml",
            "[rules]\n\"dart/include_file_not_found\" = \"error\"\n",
        ),
        ("analysis_options.yaml", "include: missing/file.yaml\n"),
    ] {
        std::fs::write(root.join(name), text).unwrap();
        let output = rasp(&root, Some(&dart), &["lint", "--no-cache", "."]);
        assert_eq!(output.status.code(), Some(1), "{name}: {output:?}");
        std::fs::write(root.join("rasp.toml"), "").unwrap();
    }
}

#[test]
fn lint_fix_keeps_the_fixes_in_files_that_import_a_file_it_takes_back() {
    let Some(dart) = official() else {
        return;
    };
    let common = "export 'package:old/old.dart';\n";
    let (_dir, root) = demo(&[
        ("old/pubspec.yaml", PUBSPEC),
        (
            "old/lib/old.dart",
            "@Deprecated('Use fresh')\nlibrary;\n\nclass Made {}\n",
        ),
        (
            "old/lib/fix_data.yaml",
            "version: 1\ntransforms:\n  - title: 'Move'\n    date: 2026-01-01\n    library: 'package:old/old.dart'\n    changes:\n      - kind: 'replacedBy'\n        newLibrary: 'package:fresh/fresh.dart'\n",
        ),
        ("app/pubspec.yaml", PUBSPEC),
        (
            "app/analysis_options.yaml",
            "linter:\n  rules:\n    - unnecessary_new\n",
        ),
        (
            "app/.dart_tool/package_config.json",
            r#"{"configVersion":2,"packages":[{"name":"old","rootUri":"../../old","packageUri":"lib/","languageVersion":"3.10"}]}"#,
        ),
        ("app/lib/common.dart", common),
        (
            "app/lib/user.dart",
            "import 'common.dart';\n\nMade made() => new Made();\n",
        ),
    ]);
    let output = rasp(&root, Some(&dart), &["lint", "--fix", "app"]);
    let said = String::from_utf8_lossy(&output.stderr);
    let text = |name: &str| std::fs::read_to_string(root.join("app/lib").join(name)).unwrap();
    assert_eq!(text("common.dart"), common, "{said}");
    assert_eq!(
        text("user.dart"),
        "import 'common.dart';\n\nMade made() => Made();\n",
        "{said}"
    );
    assert!(said.contains("app/lib/common.dart was not fixed"), "{said}");
    assert!(!said.contains("app/lib/user.dart"), "{said}");
}

#[test]
fn rules_that_every_package_finds_give_no_warning_above_the_packages() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = demo(&[
        (
            "analysis_options.yaml",
            "include: package:house/rules.yaml\n",
        ),
        (
            "house/lib/rules.yaml",
            "linter:\n  rules:\n    - avoid_print\n",
        ),
        ("one/pubspec.yaml", PUBSPEC),
        ("one/lib/a.dart", "void main() => print(1);\n"),
        ("two/pubspec.yaml", PUBSPEC),
        ("two/lib/b.dart", "void main() => print(1);\n"),
    ]);
    let config = r#"{"configVersion":2,"packages":[{"name":"house","rootUri":"../../house","packageUri":"lib/","languageVersion":"3.0"}]}"#;
    for (package, is_whole) in [("one", false), ("two", true)] {
        let tool = root.join(package).join(".dart_tool");
        std::fs::create_dir_all(&tool).unwrap();
        std::fs::write(tool.join("package_config.json"), config).unwrap();
        let output = rasp(&root, Some(&dart), &["lint", "--no-cache", "."]);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(stdout.contains("two/lib/b.dart"), is_whole, "{stdout}");
        assert!(stdout.contains("one/lib/a.dart"), "{stdout}");
        assert_eq!(!stderr.contains("not installed"), is_whole, "{stderr}");
    }
}

#[test]
fn lint_and_fix_skip_hidden_folders_as_dart_does() {
    let Some(dart) = official() else {
        return;
    };
    let wrong = "import 'dart:io';\nvoid main() {\n  int count = 'x';\n}\n";
    for nested in [false, true] {
        let mut files = vec![
            ("pubspec.yaml", PUBSPEC),
            ("lib/a.dart", wrong),
            (".hidden/build/entry.dart", wrong),
            ("lib/.entry.dart", wrong),
            (".tools/entry/pubspec.yaml", "name: 3\n"),
            (
                ".tools/entry/analysis_options.yaml",
                "analyzer:\n  nonsense: true\n",
            ),
            (".tools/entry/lib/c.dart", wrong),
        ];
        if nested {
            files.extend([
                ("sub/pubspec.yaml", PUBSPEC),
                ("sub/lib/b.dart", wrong),
                ("sub/.hidden/entry.dart", wrong),
            ]);
        }
        let (_dir, root) = demo(&files);
        let want = analyze_findings(&dart, &root);
        assert!(want.iter().any(|found| found.0 == "lib/a.dart"), "{want:?}");
        assert!(!want.iter().any(|found| found.0.contains("entry")));
        assert_eq!(rasp_findings(&root, Some(&dart)), want);
        drop(rasp(&root, Some(&dart), &["lint", "--fix", "."]));
        for (rel, _) in &files {
            let text = std::fs::read_to_string(root.join(rel)).unwrap();
            let is_fixed = !rel.contains("pubspec") && !rel.contains("entry");
            assert_eq!(!text.contains("import") && is_fixed, is_fixed, "{rel}");
            assert!(is_fixed || files.contains(&(*rel, text.as_str())), "{rel}");
        }
    }
}

#[test]
fn lint_checks_a_hidden_file_that_is_named_and_a_project_in_a_hidden_folder() {
    let Some(dart) = official() else {
        return;
    };
    let wrong = "void main() {\n  int count = 'x';\n}\n";
    let (_dir, root) = demo(&[
        ("pubspec.yaml", PUBSPEC),
        ("lib/a.dart", ""),
        (".hidden/entry.dart", wrong),
        ("lib/.entry.dart", wrong),
        ("sub/pubspec.yaml", PUBSPEC),
        ("sub/lib/b.dart", wrong),
        (".tools/pubspec.yaml", PUBSPEC),
        (".tools/lib/c.dart", wrong),
    ]);
    for (dir, given, files) in [
        ("", &[".tools"][..], 1),
        (".tools", &["."], 1),
        ("", &[".hidden/entry.dart"], 1),
        ("", &[".hidden"], 1),
        ("", &["lib/.entry.dart"], 1),
        ("", &[".hidden/entry.dart", "sub/lib/b.dart"], 2),
        ("", &[".hidden/entry.dart", "."], 2),
        (".hidden", &["."], 1),
    ] {
        let mut args = vec!["lint", "--no-cache", "--output-format", "json"];
        args.extend(given);
        let output = rasp(&root.join(dir), Some(&dart), &args);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let found: BTreeSet<&str> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|found| found["path"].as_str())
            .collect();
        assert_eq!(found.len(), files, "{dir} {given:?}: {found:?}");
        assert_eq!(output.status.code(), Some(1), "{dir} {given:?}");
    }
}

#[test]
fn lint_checks_a_package_in_a_hidden_folder_that_no_package_holds() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = demo(&[
        (".tools/pubspec.yaml", PUBSPEC),
        (
            ".tools/lib/a.dart",
            "void main() {\n  int count = 'x';\n}\n",
        ),
    ]);
    let found = rasp_findings(&root, Some(&dart));
    assert!(
        found.iter().any(|item| item.0 == ".tools/lib/a.dart"),
        "{found:?}"
    );
}

#[test]
fn a_fix_that_would_stop_the_file_from_compiling_is_not_written() {
    let Some(dart) = official() else {
        return;
    };
    let extension = "extension Search<E> on List<E> {\n  int find(E value, [int Function(E, E)? compare]) {\n    compare ??= (a, b) => 0;\n    var first = this[0];\n    return compare(first, value);\n  }\n}\n\nvoid all<T>(List<T> values, int Function(T, T)? order) {\n  sort(values, order ?? (a, b) => 0);\n}\n\nvoid sort<S>(List<S> values, int Function(S, S) order) {}\n";
    let (_dir, root) = demo(&[
        ("pubspec.yaml", PUBSPEC),
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - always_specify_types\n    - unnecessary_new\n",
        ),
        ("lib/extension.dart", extension),
        ("lib/fine.dart", "Object made() => new Object();\n"),
    ]);
    let output = rasp(&root, Some(&dart), &["lint", "--fix", "."]);
    let said = String::from_utf8_lossy(&output.stderr);
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("lib/extension.dart"), extension, "{said}");
    assert_eq!(read("lib/fine.dart"), "Object made() => Object();\n");
    assert!(
        said.contains("lib/extension.dart was not fixed, because that would add a compile error to lib/extension.dart"),
        "{said}"
    );
}

#[test]
fn a_fix_that_would_break_another_package_is_taken_back() {
    let Some(dart) = official() else {
        return;
    };
    let answer = "final int? answer = 42;\n";
    let (_dir, root) = demo(&[
        ("a/pubspec.yaml", "name: a\nenvironment:\n  sdk: ^3.10.0\n"),
        (
            "a/analysis_options.yaml",
            "linter:\n  rules:\n    - unnecessary_nullable_for_final_variable_declarations\n",
        ),
        ("a/lib/a.dart", answer),
        (
            "b/pubspec.yaml",
            "name: b\nenvironment:\n  sdk: ^3.10.0\ndependencies:\n  a:\n    path: ../a\n",
        ),
        (
            "b/lib/b.dart",
            "import 'package:a/a.dart';\n\nfinal values = [answer];\n\nvoid more() => values.add(null);\n",
        ),
    ]);
    for package in ["a", "b"] {
        let got = Command::new(&dart)
            .args(["pub", "get", "--offline"])
            .current_dir(dunce::simplified(&root.join(package)))
            .output()
            .unwrap();
        assert!(got.status.success(), "{got:?}");
    }
    let fixed = || {
        let output = rasp(&root, Some(&dart), &["lint", "--fix", "a"]);
        (
            std::fs::read_to_string(root.join("a/lib/a.dart")).unwrap(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let (text, said) = fixed();
    assert_eq!(text, answer, "{said}");
    assert!(
        said.contains("a/lib/a.dart was not fixed, because that would add a compile error to b/lib/b.dart; none of the fixes in that file were applied"),
        "{said}"
    );
    std::fs::remove_dir_all(root.join("b/.dart_tool")).unwrap();
    let (text, said) = fixed();
    assert_eq!(text, "final int answer = 42;\n", "{said}");
    assert!(
        said.contains("the fixes were not checked against b: run `dart pub get` there first"),
        "{said}"
    );
}

#[test]
fn lint_fix_leaves_a_file_an_included_config_excludes() {
    let Some(dart) = official() else {
        return;
    };
    let untidy = "Object a() => new Object();\n";
    let (_dir, root) = demo(&[
        ("pubspec.yaml", PUBSPEC),
        ("analysis_options.yaml", "include: base.yaml\n"),
        (
            "base.yaml",
            "analyzer:\n  exclude:\n    - lib/generated/**\nlinter:\n  rules:\n    - unnecessary_new\n",
        ),
        ("lib/generated/a.dart", untidy),
        ("lib/b.dart", untidy),
    ]);
    drop(rasp(
        &root,
        Some(&dart),
        &["lint", "--fix", "lib/generated/a.dart", "lib/b.dart"],
    ));
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("lib/generated/a.dart"), untidy);
    assert_ne!(read("lib/b.dart"), untidy);
}

#[cfg(unix)]
fn server(outside: &Path, answer: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let dart = outside.join("dart");
    let script = format!(
        r#"#!/bin/sh
[ "$1" = language-server ] || exit 0
file="$PWD/lib/a.dart"
reply() {{ printf '{{"id":"%s"%s}}\n' "$id" "$1"; }}
fix() {{ reply ",\"result\":{{\"edits\":[{{\"file\":\"$file\",\"edits\":[{{\"offset\":14,\"length\":4,\"replacement\":\"\"}}]}}]}}"; }}
printf 'a line that is no message\n{{"event":"server.connected","params":{{}}}}\n'
while read -r line; do
  id=${{line#*\"id\":\"}}
  id=${{id%%\"*}}
  case "$line" in
  *setAnalysisRoots*)
    reply
    printf '{{"event":"server.status","params":{{"analysis":{{"isAnalyzing":false}}}}}}\n'
    ;;
  *bulkFixes*)
    {answer}
    ;;
  *getErrors*)
    reply ",\"result\":{{\"errors\":[$(cat "$0.errors" 2>/dev/null)]}}"
    ;;
  *) reply ;;
  esac
done
"#
    );
    std::fs::write(&dart, script).unwrap();
    std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
    dart
}

#[cfg(unix)]
#[test]
fn a_file_the_server_refuses_does_not_keep_the_others_from_their_fixes() {
    let source = "Object a() => new Object();\n";
    for (failing, reason) in [
        (
            r#"reply ',"error":{"code":"SERVER_ERROR","message":"no fixes for b"}'"#,
            "no fixes for b",
        ),
        (
            r#"reply ',"result":{"edits":[],"message":"b has no package"}'"#,
            "b has no package",
        ),
        (
            r#"printf '{"event":"server.error","params":{"message":"Exception while getting bulk fixes"}}\n'"#,
            "the Dart analysis server crashed while it looked for fixes",
        ),
    ] {
        let outside = tempfile::tempdir().unwrap();
        let answer = format!(
            "case \"$line\" in *b.dart*) {failing} ;; *) if [ -n \"$answered\" ]; then reply; else answered=1; fix; fi ;; esac"
        );
        let dart = server(outside.path(), &answer);
        let (_dir, root) = demo(&[
            ("pubspec.yaml", PUBSPEC),
            ("lib/a.dart", source),
            ("lib/b.dart", source),
            ("lib/c.dart", source),
        ]);
        let output = rasp(&root, Some(&dart), &["lint", "--fix", "."]);
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        assert_eq!(read("lib/a.dart"), "Object a() => Object();\n");
        assert_eq!(read("lib/b.dart"), source, "{output:?}");
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        let said = String::from_utf8_lossy(&output.stderr);
        let named = format!("dart fix failed in lib/b.dart: {reason}");
        assert!(said.contains(&named), "{said}");
    }
}

#[cfg(unix)]
#[test]
fn a_dart_fix_is_checked_with_the_errors_of_the_new_text() {
    let source = "Object a() => new Object();\n";
    let (_dir, root) = demo(&[("pubspec.yaml", PUBSPEC), ("lib/a.dart", source)]);
    let outside = tempfile::tempdir().unwrap();
    let dart = server(
        outside.path(),
        "if [ -n \"$answered\" ]; then reply; else answered=1; fix; fi",
    );
    let after_fix = |error: &str| {
        std::fs::write(outside.path().join("dart.errors"), error).unwrap();
        drop(rasp(&root, Some(&dart), &["lint", "--fix", "lib/a.dart"]));
        std::fs::read_to_string(root.join("lib/a.dart")).unwrap()
    };
    let broken = r#"{"type":"COMPILE_TIME_ERROR","code":"undefined_class"}"#;
    assert_eq!(after_fix(broken), source);
    let hint = r#"{"type":"HINT","code":"unused_import"}"#;
    assert_eq!(after_fix(hint), "Object a() => Object();\n");
}

#[test]
fn lint_skips_the_files_dart_analyze_skips_beside_a_nested_package() {
    let Some(dart) = official() else {
        return;
    };
    let wrong = "int count = \"x\";\n";
    let (_dir, root) = demo(&[
        ("pubspec.yaml", PUBSPEC),
        ("analysis_options.yaml", "include: shared.yaml\n"),
        (
            "shared.yaml",
            "analyzer:\n  exclude:\n    - test/made.dart\n",
        ),
        ("lib/main.dart", wrong),
        ("test/made.dart", wrong),
        ("test/fixtures/one/pubspec.yaml", PUBSPEC),
        ("test/fixtures/one/lib/one.dart", wrong),
        (".hidden/main.dart", wrong),
    ]);
    let want = analyze_findings(&dart, &root);
    assert!(
        want.iter()
            .map(|key| key.0.as_str())
            .eq(["lib/main.dart", "test/fixtures/one/lib/one.dart"]),
        "{want:?}"
    );
    assert_eq!(rasp_findings(&root, Some(&dart)), want);
}

#[test]
fn files_that_the_analyzer_excludes_are_named_and_not_counted() {
    let wrong = "int count = \"x\";\n";
    let (_dir, root) = demo(&[
        ("pubspec.yaml", PUBSPEC),
        (
            "analysis_options.yaml",
            "include: shared.yaml\nanalyzer:\n  exclude:\n    - lib/made/**\n",
        ),
        ("shared.yaml", "analyzer:\n  exclude:\n    - lib/*.g.dart\n"),
        ("lib/main.dart", wrong),
        ("lib/main.g.dart", wrong),
        ("lib/made/a.dart", wrong),
    ]);
    let Some(dart) = official() else {
        return;
    };
    let left_out = |path: &str| {
        serde_json::json!({
            "path": path,
            "reason": "left out by analysis_options.yaml",
            "byDesign": true
        })
    };
    let both = [left_out("lib/made/a.dart"), left_out("lib/main.g.dart")];
    for (target, skipped, checked) in [
        ("lib", &both[..], 1),
        ("lib/made", &both[..1], 0),
        ("lib/main.g.dart", &both[1..], 0),
    ] {
        for _ in 0..2 {
            let output = rasp(
                &root,
                Some(&dart),
                &["lint", "--output-format=json", target],
            );
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(report["skipped"], serde_json::json!(skipped), "{report}");
            assert_eq!(report["filesChecked"], checked, "{report}");
            assert_eq!(report["summary"]["complete"], true, "{report}");
        }
    }
}

#[test]
fn a_nested_package_that_is_not_installed_gets_a_notice_and_no_error() {
    let Some(dart) = official() else {
        return;
    };
    let named = |name: &str| PUBSPEC.replace("demo", name);
    let rules = "include: package:lints/recommended.yaml\n";
    let (_dir, root) = demo(&[
        ("pubspec.yaml", PUBSPEC),
        (
            ".dart_tool/package_config.json",
            r#"{"configVersion":2,"packages":[{"name":"demo","rootUri":"../","packageUri":"lib/","languageVersion":"3.10"},{"name":"member","rootUri":"../member/","packageUri":"lib/","languageVersion":"3.10"}]}"#,
        ),
        ("lib/a.dart", "int one() => 1;\n"),
        ("tool/pubspec.yaml", &named("tool")),
        ("tool/analysis_options.yaml", rules),
        ("tool/lib/b.dart", "int two() => 2;\n"),
        ("member/pubspec.yaml", &named("member")),
        ("member/lib/c.dart", "int three() => 3;\n"),
    ]);
    let output = rasp(&root, Some(&dart), &["lint", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{output:?}");
    assert!(
        stderr.contains("tool/analysis_options.yaml includes the rules of a package"),
        "{stderr}"
    );
    std::fs::write(root.join("member/analysis_options.yaml"), rules).unwrap();
    let output = rasp(&root, Some(&dart), &["lint", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        stdout.contains("member/analysis_options.yaml") && !stdout.contains("tool/"),
        "{stdout}"
    );
}

#[cfg(unix)]
#[test]
fn a_line_break_in_a_path_never_costs_the_file_or_hides_it() {
    let Some(dart) = official() else {
        return;
    };
    let ugly = "void main( ) { print( 'aaaaaaaaaa', ); }\n";
    let neat = "void main() {\n  print('aaaaaaaaaa');\n}\n";
    for (folder, names) in [
        ("a", &["new\nline.dart"][..]),
        ("b\nc", &["plain.dart"][..]),
        (
            "d",
            &["re\rturn.dart", "new\nline/b.dart", "new\nline/c.dart"][..],
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join(folder);
        for name in names {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, ugly).unwrap();
        }
        let output = rasp(&root, Some(&dart), &["fmt", "."]);
        assert!(output.status.success(), "{output:?}");
        for name in names {
            let now = std::fs::read_to_string(root.join(name)).unwrap();
            assert_eq!(now, neat, "{name:?}");
            std::fs::write(root.join(name), "void main( {\n").unwrap();
        }
        let output = rasp(&root, Some(&dart), &["lint", "--output-format", "json"]);
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let found = report["diagnostics"].as_array().unwrap();
        for name in names {
            assert!(found.iter().any(|item| item["path"] == *name), "{report}");
        }
    }
}

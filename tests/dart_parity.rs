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

fn rasp(root: &Path, dart: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_DART", dart)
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
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = project();
    std::fs::write(root.join("lib/broken.dart"), "void main( {\n").unwrap();
    std::fs::write(
        root.join("analysis_options.yaml"),
        "include: package:lints/core.yaml\n",
    )
    .unwrap();
    let output = rasp(&root, &dart, &["fmt", "lib/broken.dart"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let first = stdout.lines().next().unwrap();
    assert!(first.contains("Could not format"), "{stdout}");
}

#[test]
fn fmt_matches_dart_format() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = project();
    let output = rasp(&root, &dart, &["fmt", "."]);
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
    let output = rasp(&root, &dart, &["fmt", "lib"]);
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

#[cfg(unix)]
#[test]
fn a_dart_that_depends_on_the_folder_never_formats_two_folders_at_once() {
    use std::os::unix::fs::PermissionsExt as _;

    const SHIM: &str = r#"#!/bin/sh
own="// $(basename "$PWD")"
case "$*" in
*--output=json*)
    for path in "$@"; do
        case "$path" in
        /*)
            text=$(cat "$path")
            [ "$text" = "// new" ] && text=$own
            printf '{"path":"%s","source":"%s\\n"}\n' "$path" "$text"
            ;;
        esac
    done
    ;;
*)
    text=$(cat)
    [ "$text" = "// new" ] && text=$own
    printf '%s\n' "$text"
    ;;
esac
"#;
    let outside = tempfile::tempdir().unwrap();
    let dart = outside.path().join("dart");
    std::fs::write(&dart, SHIM).unwrap();
    std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let names: Vec<(&str, String)> = (0..200)
        .map(|index| {
            let folder = if index % 3 == 0 { "one" } else { "two" };
            (folder, format!("{folder}/f{index}.dart"))
        })
        .collect();
    for (_, name) in &names {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "// new\n").unwrap();
    }
    let output = rasp(&root, &dart, &["fmt", "."]);
    assert!(output.status.success(), "{output:?}");
    for (folder, name) in &names {
        let got = std::fs::read_to_string(root.join(name)).unwrap();
        assert_eq!(got, format!("// {folder}\n"), "{name}");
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
    let output = rasp(&root.join("app"), &dart, &["lint", "--fix", "."]);
    let errors = String::from_utf8_lossy(&output.stderr);
    let said = String::from_utf8_lossy(&output.stdout) + &*errors;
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
    drop(rasp(&root, &dart, &["lint", "--fix", "app/lib/b.dart"]));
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
    let output = rasp(&fresh, &dart, &["fmt", "lib"]);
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
    let output = rasp(&root, &dart, &["lint", "."]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stdout.contains("incomplete") && stderr.contains("the analysis server crashed"),
        "files dart never analyzed are not reported as clean: {stdout}{stderr}"
    );
}

fn rasp_findings(root: &Path, dart: &Path) -> BTreeSet<Key> {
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
    assert_eq!(rasp_findings(&root, &dart), want);
}

#[cfg(unix)]
#[test]
fn lint_analyzes_a_package_without_the_packages_inside_it() {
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
    drop(rasp(&root, &fake, &["lint", "."]));
    let asked = std::fs::read_to_string(root.join("asked")).unwrap();
    let mut asked: Vec<&str> = asked
        .lines()
        .map(|line| {
            line.strip_prefix(root.to_str().unwrap())
                .unwrap()
                .trim_start_matches('/')
        })
        .collect();
    asked.sort_unstable();
    assert_eq!(
        asked,
        [
            "bin",
            "packages/one",
            "packages/shared.dart",
            "pubspec.yaml"
        ]
    );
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
        drop(rasp(&root, &fake, &args));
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
fn a_pubspec_alone_asks_for_no_dart_sdk() {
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
    assert!(!stderr.contains("Dart SDK"), "{stderr}");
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
        let output = rasp(&root, &dart, &["lint", "--fix", given]);
        assert!(output.status.success(), "{given}: {output:?}");
        assert_eq!(read("lib/main.dart"), code, "{given}");
        assert_eq!(read("pubspec.yaml"), pubspec, "{given}");
        assert_eq!(read("analysis_options.yaml"), options, "{given}");
    }
    drop(rasp(&root, &dart, &["lint", "--fix", "."]));
    assert_eq!(read("lib/main.dart"), code.replace("new ", ""));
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
    assert_eq!(rasp_findings(&root, &dart), want);
}

#[test]
fn lint_fix_leaves_the_pubspec_alone() {
    let Some(dart) = official() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let pubspec = "name: demo\nenvironment:\n  sdk: ^3.10.0\n";
    for (rel, text) in [
        ("pubspec.yaml", pubspec),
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
    ] {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    drop(rasp(&root, &dart, &["lint", "--fix", "."]));
    assert_eq!(
        std::fs::read_to_string(root.join("pubspec.yaml")).unwrap(),
        pubspec
    );
    assert!(
        !std::fs::read_to_string(root.join("lib/main.dart"))
            .unwrap()
            .contains("new ")
    );
}

#[test]
fn lint_fix_writes_only_the_files_it_was_given() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = project();
    let untidy = "Object made() => new Object();\n";
    let names = ["asked", "other", "generated"];
    for name in names {
        std::fs::write(root.join(format!("lib/{name}.dart")), untidy).unwrap();
    }
    std::fs::write(root.join(".gitignore"), "/lib/generated.dart\n").unwrap();
    let untouched = || {
        names.map(|name| {
            std::fs::read_to_string(root.join(format!("lib/{name}.dart"))).unwrap() == untidy
        })
    };
    drop(rasp(&root, &dart, &["lint", "--fix", "lib/asked.dart"]));
    assert_eq!(untouched(), [false, true, true]);
    drop(rasp(&root, &dart, &["lint", "--fix", "."]));
    assert_eq!(untouched(), [false, false, true]);
}

#[test]
fn lint_fix_takes_back_the_import_a_part_adds_to_a_library_it_was_not_given() {
    let Some(dart) = official() else {
        return;
    };
    for own_fix in ["", "\nObject made() => new Object();\n"] {
        part_and_library(
            &dart,
            &format!("import 'b.dart';\n\npart 'part.dart';\n{own_fix}"),
        );
    }
}

fn part_and_library(dart: &Path, library: &str) {
    let part = "part of 'library.dart';\n\nvoid f() {\n  var x = make();\n  print(x);\n}\n";
    let old = "Object made() => new Object();\n";
    let files = [
        ("pubspec.yaml", "name: demo\nenvironment:\n  sdk: ^3.10.0\n"),
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - always_specify_types\n    - unnecessary_new\n",
        ),
        ("lib/library.dart", library),
        ("lib/part.dart", part),
        ("lib/b.dart", "import 'c.dart';\n\nC make() => C();\n"),
        ("lib/c.dart", "class C {}\n"),
        ("lib/old.dart", old),
    ];
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    for (rel, text) in files {
        std::fs::write(root.join(rel), text).unwrap();
    }
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    drop(rasp(
        &root,
        dart,
        &["lint", "--fix", "lib/part.dart", "lib/old.dart"],
    ));
    assert_eq!(read("lib/library.dart"), library);
    assert_eq!(
        read("lib/part.dart"),
        part,
        "without the import the new type is unknown"
    );
    assert_ne!(read("lib/old.dart"), old);
    std::fs::write(root.join("lib/old.dart"), old).unwrap();
    drop(rasp(
        &root,
        dart,
        &["lint", "--fix", "lib/library.dart", "lib/old.dart"],
    ));
    assert_eq!(read("lib/library.dart"), library.replace("new ", ""));
    assert_eq!(read("lib/part.dart"), part);
    drop(rasp(&root, dart, &["lint", "--fix", "."]));
    assert!(read("lib/library.dart").contains("import 'c.dart';"));
    assert!(read("lib/part.dart").contains("C x = make();"));
}

fn tree(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

const PUBSPEC: (&str, &str) = ("pubspec.yaml", "name: demo\nenvironment:\n  sdk: ^3.10.0\n");

const TYPED: (&str, &str) = (
    "analysis_options.yaml",
    "linter:\n  rules:\n    - always_specify_types\n    - unnecessary_new\n",
);

const PART: &str = "part of 'library.dart';\n\nvoid f() {\n  var x = make();\n  print(x);\n}\n";

const MAKER: (&str, &str) = ("lib/b.dart", "import 'c.dart';\n\nC make() => C();\n");

#[test]
fn an_asked_library_keeps_its_own_fixes_when_only_its_part_needs_an_import() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = tree(&[
        PUBSPEC,
        TYPED,
        MAKER,
        ("lib/c.dart", "class C {}\n"),
        (
            "lib/library.dart",
            "import 'b.dart';\n\npart 'part.dart';\n\nObject made() => new Object();\n",
        ),
        ("lib/part.dart", PART),
    ]);
    drop(rasp(&root, &dart, &["lint", "--fix", "lib/library.dart"]));
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(
        read("lib/library.dart"),
        "import 'b.dart';\n\npart 'part.dart';\n\nObject made() => Object();\n"
    );
    assert_eq!(read("lib/part.dart"), PART);
}

#[test]
fn a_part_is_left_alone_when_its_library_would_swap_an_import() {
    let Some(dart) = official() else {
        return;
    };
    let library = "import 'a.dart';\nimport 'b.dart';\n\npart 'part.dart';\n";
    for (part, name) in [
        (PART, ""),
        (
            &*PART.replace("'library.dart'", "demo.lib"),
            "library demo.lib;\n\n",
        ),
    ] {
        let library = format!("{name}{library}");
        let (_dir, root) = tree(&[
            PUBSPEC,
            TYPED,
            MAKER,
            ("lib/c.dart", "class C {}\n"),
            ("lib/a.dart", "class Unused {}\n"),
            ("lib/library.dart", &library),
            ("lib/part.dart", part),
        ]);
        drop(rasp(&root, &dart, &["lint", "--fix", "lib/part.dart"]));
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        assert_eq!(read("lib/library.dart"), library);
        assert_eq!(read("lib/part.dart"), part, "C is not imported");
        let output = rasp(&root, &dart, &["lint", "--fix", "."]);
        assert!(
            read("lib/library.dart").contains("import 'c.dart';"),
            "{output:?}"
        );
        assert!(!read("lib/library.dart").contains("a.dart"));
        assert!(read("lib/part.dart").contains("C x = make();"));
    }
}

#[test]
fn a_library_dart_fix_crashes_on_does_not_stop_the_other_fixes() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = tree(&[
        PUBSPEC,
        TYPED,
        MAKER,
        ("lib/c.dart", "class C {}\n"),
        ("lib/unused.dart", "class Unused {}\n"),
        (
            "lib/library.dart",
            "import 'b.dart';\nimport 'unused.dart';\n\npart 'part.dart';\n",
        ),
        ("lib/part.dart", PART),
        ("lib/first.dart", "Object made() => new Object();\n"),
        ("lib/second.dart", "Object made() => new Object();\n"),
        ("lib/z.dart", "Object made() => new Object();\n"),
    ]);
    drop(rasp(&root, &dart, &["lint", "--fix", "."]));
    for rel in ["lib/first.dart", "lib/second.dart", "lib/z.dart"] {
        assert_eq!(
            std::fs::read_to_string(root.join(rel)).unwrap(),
            "Object made() => Object();\n"
        );
    }
}

#[test]
fn a_part_gets_the_fixes_that_need_nothing_from_its_library() {
    let Some(dart) = official() else {
        return;
    };
    for named in [
        "'../library.dart'",
        "'package:demo/library.dart'",
        "demo.lib",
    ] {
        let part = format!("// part\npart of {named};\n\nObject made() => new Object();\n");
        let library =
            "library demo.lib;\n\npart 'src/a part.dart';\n\nObject other() => new Object();\n";
        let (_dir, root) = tree(&[
            PUBSPEC,
            TYPED,
            (
                ".dart_tool/package_config.json",
                r#"{"configVersion":2,"packages":[{"name":"demo","rootUri":"../","packageUri":"lib/","languageVersion":"3.10"}]}"#,
            ),
            ("lib/library.dart", library),
            ("lib/src/a part.dart", &part),
        ]);
        drop(rasp(
            &root,
            &dart,
            &["lint", "--fix", "lib/src/a part.dart"],
        ));
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        assert_eq!(
            read("lib/src/a part.dart"),
            part.replace("new ", ""),
            "{named}"
        );
        assert_eq!(read("lib/library.dart"), library);
    }
}

#[test]
fn a_fix_that_would_stop_the_file_from_compiling_is_not_written() {
    let Some(dart) = official() else {
        return;
    };
    let prefixed = "import 'dart:async' as async;\n\nfinal made = async.Completer<int>();\nObject other() => new Object();\n";
    let extension = "extension Search<E> on List<E> {\n  int find(E value, [int Function(E, E)? compare]) {\n    compare ??= (a, b) => 0;\n    var first = this[0];\n    return compare(first, value);\n  }\n}\n\nvoid all<T>(List<T> values, int Function(T, T)? order) {\n  sort(values, order ?? (a, b) => 0);\n}\n\nvoid sort<S>(List<S> values, int Function(S, S) order) {}\n";
    let (_dir, root) = tree(&[
        PUBSPEC,
        TYPED,
        ("lib/prefixed.dart", prefixed),
        ("lib/extension.dart", extension),
        ("lib/fine.dart", "Object made() => new Object();\n"),
    ]);
    let errors = || {
        analyze_findings(&dart, &root)
            .into_iter()
            .filter(|(_, _, _, rule)| {
                ![
                    "dart/always_specify_types",
                    "dart/unnecessary_new",
                    "dart/unused_import",
                ]
                .contains(&rule.as_str())
            })
            .collect::<Vec<_>>()
    };
    let before = errors();
    drop(rasp(&root, &dart, &["lint", "--fix", "."]));
    assert_eq!(errors(), before);
    assert_eq!(
        std::fs::read_to_string(root.join("lib/fine.dart")).unwrap(),
        "Object made() => Object();\n"
    );
}

#[test]
fn a_fix_that_would_break_another_package_is_taken_back() {
    let Some(dart) = official() else {
        return;
    };
    let answer = "final int? answer = 42;\n";
    let (_dir, root) = tree(&[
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
    let output = rasp(&root, &dart, &["lint", "--fix", "a"]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        std::fs::read_to_string(root.join("a/lib/a.dart")).unwrap(),
        answer,
        "{said}"
    );
    assert!(
        said.contains("a/lib/a.dart was not fixed, because that would add a compile error to b/lib/b.dart; none of the fixes in that file were applied"),
        "{said}"
    );
}

#[test]
fn a_fix_says_which_dependent_it_could_not_check() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = tree(&[
        ("a/pubspec.yaml", "name: a\nenvironment:\n  sdk: ^3.10.0\n"),
        (
            "a/analysis_options.yaml",
            "linter:\n  rules:\n    - unnecessary_new\n",
        ),
        ("a/lib/a.dart", "Object made() => new Object();\n"),
        (
            "b/pubspec.yaml",
            "name: b\nenvironment:\n  sdk: ^3.10.0\ndependencies:\n  a:\n    path: ../a\n",
        ),
        (
            "b/lib/b.dart",
            "import 'package:a/a.dart';\n\nfinal value = made();\n",
        ),
    ]);
    let output = rasp(&root, &dart, &["lint", "--fix", "a"]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        std::fs::read_to_string(root.join("a/lib/a.dart")).unwrap(),
        "Object made() => Object();\n",
        "{said}"
    );
    assert!(
        said.contains("the fixes were not checked against b: run dart pub get there first"),
        "{said}"
    );
}

#[test]
fn lint_fix_keeps_every_byte_that_no_fix_asks_for() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = tree(&[
        PUBSPEC,
        TYPED,
        ("lib/empty.dart", ""),
        (
            "lib/broken.dart",
            "void f( {\nObject a() => new Object();\n",
        ),
        (
            "lib/marked.dart",
            "\u{feff}// é😀\r\nString b = '😀'; Object a() => new Object();\r\nObject c() => new Object();",
        ),
        ("a folder/tool.dart", "Object a() => new Object();\n"),
    ]);
    let invalid = b"// \xff\nObject a() => new Object();\n";
    std::fs::write(root.join("lib/invalid.dart"), invalid).unwrap();
    drop(rasp(&root, &dart, &["lint", "--fix", "."]));
    let read = |rel: &str| std::fs::read(root.join(rel)).unwrap();
    assert_eq!(read("lib/empty.dart"), b"");
    assert_eq!(
        read("lib/broken.dart"),
        b"void f( {\nObject a() => new Object();\n"
    );
    assert_eq!(read("lib/invalid.dart"), invalid);
    assert_eq!(
        String::from_utf8(read("lib/marked.dart")).unwrap(),
        "\u{feff}// é😀\r\nString b = '😀'; Object a() => Object();\r\nObject c() => Object();"
    );
    assert_eq!(read("a folder/tool.dart"), b"Object a() => Object();\n");
}

#[test]
fn lint_fix_leaves_a_file_an_included_config_excludes() {
    let Some(dart) = official() else {
        return;
    };
    let untidy = "Object a() => new Object();\n";
    let (_dir, root) = tree(&[
        PUBSPEC,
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
        &dart,
        &["lint", "--fix", "lib/generated/a.dart", "lib/b.dart"],
    ));
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(read("lib/generated/a.dart"), untidy);
    assert_ne!(read("lib/b.dart"), untidy);
}

#[cfg(unix)]
#[test]
fn lint_fix_writes_a_linked_file_once_and_keeps_its_mode() {
    use std::os::unix::fs::PermissionsExt as _;

    let Some(dart) = official() else {
        return;
    };
    let untidy = "Object a() => new Object();\n";
    let (_dir, root) = tree(&[PUBSPEC, TYPED, ("lib/a.dart", untidy)]);
    std::os::unix::fs::symlink("a.dart", root.join("lib/link.dart")).unwrap();
    let mode = std::fs::Permissions::from_mode(0o640);
    std::fs::set_permissions(root.join("lib/a.dart"), mode).unwrap();
    let output = rasp(
        &root,
        &dart,
        &["lint", "--fix", "lib/a.dart", "lib/link.dart"],
    );
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(root.join("lib/a.dart")).unwrap(),
        "Object a() => Object();\n"
    );
    assert!(
        std::fs::symlink_metadata(root.join("lib/link.dart"))
            .unwrap()
            .is_symlink()
    );
    let kept = std::fs::metadata(root.join("lib/a.dart")).unwrap();
    assert_eq!(kept.permissions().mode() & 0o777, 0o640);
}

const CROWD: usize = 60;

fn crowd() -> (tempfile::TempDir, PathBuf) {
    let (dir, root) = tree(&[
        PUBSPEC,
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - unnecessary_new\n    - depend_on_referenced_packages\n",
        ),
        ("lib/asked.dart", UNASKED),
    ]);
    for number in 0..CROWD {
        std::fs::write(root.join(format!("lib/other{number}.dart")), UNASKED).unwrap();
    }
    (dir, root)
}

const UNASKED: &str = "import 'package:other/other.dart';\n\nObject made() => new Object();\n";

fn disturbed(root: &Path) -> Option<String> {
    let changed = |rel: &str, text: &str| {
        std::fs::read_to_string(root.join(rel)).is_ok_and(|now| now != text)
    };
    if changed(PUBSPEC.0, PUBSPEC.1) {
        return Some(PUBSPEC.0.to_owned());
    }
    (0..CROWD)
        .map(|number| format!("lib/other{number}.dart"))
        .find(|rel| changed(rel, UNASKED))
}

fn fixing(root: &Path, dart: &Path) -> std::process::Child {
    fixing_file(root, dart, "lib/asked.dart")
}

fn fixing_file(root: &Path, dart: &Path, file: &str) -> std::process::Child {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--fix", file])
        .current_dir(root)
        .env("RASP_DART", dart)
        .env("RASP_NO_CACHE", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

fn interrupt(child: &mut std::process::Child) {
    if cfg!(unix) {
        let id = child.id().to_string();
        drop(Command::new("kill").args(["-INT", &id]).status());
    } else {
        drop(child.kill());
    }
    drop(child.wait());
}

#[test]
fn an_interrupted_lint_fix_leaves_the_files_nobody_asked_for() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = crowd();
    let started = std::time::Instant::now();
    let mut child = fixing(&root, &dart);
    while child.try_wait().unwrap().is_none() {
        if let Some(rel) = disturbed(&root) {
            interrupt(&mut child);
            panic!("{rel} changes while rasp fixes another file");
        }
    }
    let whole = started.elapsed();
    let asked = root.join("lib/asked.dart");
    let fixed = UNASKED.replace("new ", "");
    assert_eq!(std::fs::read_to_string(&asked).unwrap(), fixed);
    for moment in 0..24_u32 {
        std::fs::write(&asked, UNASKED).unwrap();
        let mut child = fixing(&root, &dart);
        std::thread::sleep(whole * moment / 24);
        interrupt(&mut child);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(disturbed(&root), None, "interrupted at {moment}/24");
        let now = std::fs::read_to_string(&asked).unwrap();
        assert!(now == UNASKED || now == fixed, "at {moment}/24: {now}");
    }
    let left = std::fs::read_dir(root.join("lib")).unwrap().count();
    assert!(
        cfg!(windows) || left == CROWD + 1,
        "no half written file stays"
    );
}

#[cfg(unix)]
fn server(outside: &Path, answer: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;

    let dart = outside.join("dart");
    std::fs::write(
        &dart,
        format!(
            r#"#!/bin/sh
[ "$1" = language-server ] || exit 0
file="$PWD/lib/a.dart"
reply() {{ printf '{{"id":"%s"%s}}\n' "$id" "$1"; }}
printf 'a line that is no message\n{{"event":"server.connected","params":{{}}}}\n'
while read -r line; do
  id=${{line#*\"id\":\"}}
  id=${{id%%\"*}}
  case "$line" in
  *setAnalysisRoots*)
    reply
    find "$PWD" -name '*.dart' | while read -r known; do
      printf '{{"event":"analysis.errors","params":{{"file":"%s","errors":[]}}}}\n' "$known"
    done
    printf '{{"event":"server.status","params":{{"analysis":{{"isAnalyzing":false}}}}}}\n'
    ;;
  *bulkFixes*)
    {answer}
    ;;
  *updateContent*)
    printf '{{"event":"analysis.errors","params":{{"file":"%s","errors":[]}}}}\n' "$file"
    reply
    ;;
  *getErrors*)
    reply ",\"result\":{{\"errors\":[$(cat "$0.errors" 2>/dev/null)]}}"
    ;;
  *) reply ;;
  esac
done
"#
        ),
    )
    .unwrap();
    std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
    dart
}

#[cfg(unix)]
#[test]
fn a_server_that_fails_is_named_and_nothing_is_written() {
    let edit = r#"reply ",\"result\":{\"edits\":[{\"file\":\"$file\",\"edits\":[{\"offset\":OFFSET,\"length\":4,\"replacement\":\"\"}]}]}""#;
    let good = format!(
        "if [ -n \"$answered\" ]; then reply; else answered=1; {}; fi",
        edit.replace("OFFSET", "14")
    );
    let far = edit.replace("OFFSET", "9000");
    let saved = format!("[ -e saved ] || {{ : > saved; echo '// saved' >> \"$file\"; }}; {good}");
    let source = "Object a() => new Object();\n";
    for (answer, limit, reason, now) in [
        ("echo 'out of luck' >&2; exit 3", "", "out of luck", source),
        ("exit 3", "", "ended before it answered", source),
        ("printf '{\"id\":4}\\n'", "", "cannot read", source),
        (
            r#"reply ',"error":{"code":"UNKNOWN_REQUEST","message":"no such request"}'"#,
            "",
            "no such request",
            source,
        ),
        (&*far, "", "do not fit the file", source),
        (
            "sleep 60",
            "[limits]\ntimeout = 2\n",
            "timed out after 2s",
            source,
        ),
        (
            &*saved,
            "",
            "changed while rasp was running",
            "Object a() => new Object();\n// saved\n",
        ),
    ] {
        let (_dir, root) = tree(&[PUBSPEC, ("lib/a.dart", source), ("rasp.toml", limit)]);
        let outside = tempfile::tempdir().unwrap();
        let dart = server(outside.path(), answer);
        let output = rasp(&root, &dart, &["lint", "--fix", "lib/a.dart"]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{answer}: {output:?}");
        assert!(stderr.contains(reason), "{answer}: {stderr}");
        assert_eq!(
            std::fs::read_to_string(root.join("lib/a.dart")).unwrap(),
            now
        );
    }
    let (_dir, root) = tree(&[PUBSPEC, ("lib/a.dart", source)]);
    let outside = tempfile::tempdir().unwrap();
    let dart = server(outside.path(), &good);
    let output = rasp(&root, &dart, &["lint", "--fix", "lib/a.dart"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(root.join("lib/a.dart")).unwrap(),
        "Object a() => Object();\n"
    );
}

#[cfg(unix)]
#[test]
fn errors_of_the_text_before_a_fix_do_not_count_as_its_check() {
    let source = "Object a() => new Object();\n";
    let (_dir, root) = tree(&[PUBSPEC, ("lib/a.dart", source)]);
    let outside = tempfile::tempdir().unwrap();
    let dart = server(
        outside.path(),
        r#"if [ -n "$answered" ]; then reply; else answered=1; reply ",\"result\":{\"edits\":[{\"file\":\"$file\",\"edits\":[{\"offset\":14,\"length\":4,\"replacement\":\"\"}]}]}"; fi"#,
    );
    let after_fix = || {
        _ = fixing_file(&root, &dart, "lib/a.dart").wait().unwrap();
        std::fs::read_to_string(root.join("lib/a.dart")).unwrap()
    };
    std::fs::write(
        outside.path().join("dart.errors"),
        r#"{"type":"COMPILE_TIME_ERROR","code":"undefined_class"}"#,
    )
    .unwrap();
    assert_eq!(after_fix(), source);
    std::fs::write(outside.path().join("dart.errors"), "").unwrap();
    assert_eq!(after_fix(), "Object a() => Object();\n");
}

#[cfg(target_os = "linux")]
#[test]
fn a_comment_about_parts_does_not_load_the_package() {
    const EACH: usize = 40 * 1024 * 1024;
    let source = "// part of nothing\nObject a() => new Object();\n";
    let (_dir, root) = tree(&[PUBSPEC, ("lib/a.dart", source)]);
    for number in 0..8 {
        std::fs::write(root.join(format!("lib/big{number}.dart")), "/".repeat(EACH)).unwrap();
    }
    let outside = tempfile::tempdir().unwrap();
    let ready = outside.path().join("asked");
    let dart = server(
        outside.path(),
        &format!(": > '{}'; sleep 60", ready.display()),
    );
    let mut child = fixing_file(&root, &dart, "lib/a.dart");
    let peak = || {
        std::fs::read_to_string(format!("/proc/{}/status", child.id()))
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("VmHWM:"))
            .and_then(|size| size.trim().strip_suffix(" kB")?.parse::<usize>().ok())
            .unwrap()
    };
    let started = std::time::Instant::now();
    while !ready.exists() {
        assert!(started.elapsed().as_secs() < 60, "no server was started");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let held = peak();
    interrupt(&mut child);
    assert!(held * 1024 < 4 * EACH, "rasp held {held} kB");
}

#[cfg(unix)]
#[test]
fn lint_fix_says_which_dart_it_needs() {
    use std::os::unix::fs::PermissionsExt as _;

    let (_dir, root) = tree(&[PUBSPEC, ("lib/a.dart", "Object a() => new Object();\n")]);
    let outside = tempfile::tempdir().unwrap();
    let dart = outside.path().join("dart");
    std::fs::write(
        &dart,
        "#!/bin/sh\n[ \"$1\" = analyze ] && exit 0\necho 'Could not find an option named \"protocol\".' >&2\nexit 64\n",
    )
    .unwrap();
    std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = rasp(&root, &dart, &["lint", "--fix", "."]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Dart 2.12 or newer"), "{stderr}");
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
    drop(rasp(&root, &dart, &["lint", "--fix", "."]));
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
    let output = rasp(&root, dart, &["lint", "--output-format", "json", "."]);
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
    assert_eq!(rasp_findings(&root, &dart), want);
    drop(rasp(&root, &dart, &["lint", "--fix", "."]));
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
    drop(rasp(&root, &dart, &["lint", "--no-cache", "."]));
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
        let output = rasp(&root, &dart, &["lint", "--no-cache", given]);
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
    let output = rasp(&root, &dart, &["lint", "--no-cache", "lib"]);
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
        rasp_findings(&root, &dart)
            .iter()
            .any(|key| key.0 == "analysis_options.yaml"),
        "a missing local file is still an error"
    );
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_written_does_not_keep_the_others_from_their_fixes() {
    let Some(dart) = official() else {
        return;
    };
    let source = "Object a() => new Object();\n";
    let (_dir, root) = tree(&[
        PUBSPEC,
        TYPED,
        ("lib/a.dart", source),
        ("lib/b.dart", source),
        ("lib/c.dart", source),
    ]);
    let locked = root.join("lib/b.dart");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o444);
    std::fs::set_permissions(&locked, mode).unwrap();
    if std::fs::OpenOptions::new()
        .write(true)
        .open(&locked)
        .is_ok()
    {
        return;
    }
    let output = rasp(&root, &dart, &["lint", "--fix", "."]);
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    for (rel, now) in [
        ("lib/a.dart", "Object a() => Object();\n"),
        ("lib/b.dart", source),
        ("lib/c.dart", "Object a() => Object();\n"),
    ] {
        assert_eq!(read(rel), now, "{rel}: {output:?}");
    }
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("b.dart"),
        "{output:?}"
    );
}

#[test]
fn a_finding_in_the_analysis_options_or_the_pubspec_is_shown() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = tree(&[
        (
            "pubspec.yaml",
            "name: demo\nenvironment:\n  sdk: ^3.10.0\ndependencies:\n  gone:\n    path: ../gone\n",
        ),
        ("analysis_options.yaml", "include: gone/recommended.yaml\n"),
        ("lib/a.dart", "int a = 1;\n"),
        ("other/pubspec.yaml", "name: other\n"),
        ("other/analysis_options.yaml", "include: gone.yaml\n"),
        ("other/lib/b.dart", "int b = 1;\n"),
    ]);
    let output = rasp(&root, &dart, &["lint", "lib/a.dart"]);
    let shown = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(shown.contains("dart/include_file_not_found"), "{output:?}");
    assert!(shown.contains("dart/path_does_not_exist"), "{output:?}");
    assert!(!shown.contains("other"), "{output:?}");
}

#[cfg(unix)]
#[test]
fn a_file_the_server_refuses_does_not_keep_the_others_from_their_fixes() {
    let crash = r#"printf '{"event":"server.error","params":{"message":"Error while getting bulk fixes"}}\n'"#;
    for (failing, reason) in [
        (
            r#"reply ',"error":{"code":"SERVER_ERROR","message":"no fixes for b"}'"#,
            "edit.bulkFixes: no fixes for b",
        ),
        (
            r#"reply ',"result":{"edits":[],"message":"b has no package"}'"#,
            "edit.bulkFixes: b has no package",
        ),
        (crash, "the Dart analysis server crashed"),
    ] {
        let outside = tempfile::tempdir().unwrap();
        let fixing = r#"if [ -n "$answered" ]; then reply; else answered=1
       reply ",\"result\":{\"edits\":[{\"file\":\"$file\",\"edits\":[{\"offset\":14,\"length\":4,\"replacement\":\"\"}]}]}"; fi"#;
        let dart = server(
            outside.path(),
            &format!("case \"$line\" in *b.dart*) {failing} ;; *) {fixing} ;; esac"),
        );
        let source = "Object a() => new Object();\n";
        let (_dir, root) = tree(&[PUBSPEC, ("lib/a.dart", source), ("lib/b.dart", source)]);
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        for _ in 0..2 {
            let output = rasp(&root, &dart, &["lint", "--fix", "."]);
            assert_eq!(read("lib/a.dart"), "Object a() => Object();\n");
            assert_eq!(read("lib/b.dart"), source, "{output:?}");
            let said = String::from_utf8_lossy(&output.stderr).into_owned();
            let named = format!("dart fix failed in lib/b.dart: {reason}");
            assert!(said.contains(&named), "{said}");
            std::fs::write(root.join("lib/a.dart"), source).unwrap();
        }
    }
}

#[cfg(unix)]
#[test]
fn lint_fix_with_nothing_left_to_fix_is_remembered_for_the_same_files_only() {
    let Some(dart) = official() else {
        return;
    };
    let (_dir, root) = tree(&[
        PUBSPEC,
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - always_declare_return_types\n    - unnecessary_new\n",
        ),
        ("lib/a.dart", "class B {}\n\nB b = new B();\n"),
        ("lib/b.dart", "class Base {\n  foo() => 1;\n}\n"),
        (
            "lib/c.dart",
            "import 'b.dart';\n\nclass C extends Base {\n  String foo() => 'x';\n}\n",
        ),
    ]);
    let outside = tempfile::tempdir().unwrap();
    let log = outside.path().join("runs");
    let logging = outside.path().join("sdk/bin/dart");
    std::fs::create_dir_all(logging.parent().unwrap()).unwrap();
    let script = format!(
        "#!/bin/sh\necho \"$1\" >> '{}'\nexec '{}' \"$@\"\n",
        log.display(),
        dart.display()
    );
    std::fs::write(&logging, script).unwrap();
    std::fs::write(outside.path().join("sdk/version"), "1\n").unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&logging, mode).unwrap();
    let fix = |path: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["lint", "--fix", path])
            .current_dir(&root)
            .env("RASP_DART", &logging)
            .env("RASP_CACHE_DIR", outside.path().join("cache"))
            .env_remove("RASP_NO_CACHE")
            .env_remove("GITHUB_ACTIONS")
            .output()
            .unwrap();
        assert!(output.status.code().is_some_and(|code| code < 2));
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let read = || std::fs::read_to_string(root.join("lib/a.dart")).unwrap();
    let runs = || std::fs::read_to_string(&log).unwrap().lines().count();
    for _ in 0..2 {
        let said = fix(".");
        assert!(
            said.contains("lib/a.dart and 1 more file were not fixed, because that would add a compile error to lib/c.dart"),
            "{said}"
        );
    }
    drop(fix("lib/a.dart"));
    assert_eq!(read(), "class B {}\n\nB b = B();\n");
    drop(fix("lib/a.dart"));
    let before = runs();
    drop(fix("lib/a.dart"));
    assert_eq!(runs(), before);
    std::fs::write(root.join("lib/a.dart"), "class B {}\n\nB b = new B();\n").unwrap();
    drop(fix("lib/a.dart"));
    assert_eq!(read(), "class B {}\n\nB b = B();\n");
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
            PUBSPEC,
            (
                "analysis_options.yaml",
                "linter:\n  rules:\n    - always_specify_types\n    - unnecessary_new\n",
            ),
            ("lib/library.dart", &*library),
            ("lib/part.dart", part),
            ("lib/b.dart", "import 'c.dart';\n\nC make() => C();\n"),
            ("lib/c.dart", "class C {}\n"),
            ("lib/old.dart", old),
        ];
        for asked in ["lib/part.dart", "lib/library.dart"] {
            let (_dir, root) = tree(&files);
            let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
            let output = rasp(&root, &dart, &["lint", "--fix", asked, "lib/old.dart"]);
            let said = String::from_utf8_lossy(&output.stderr);
            assert_eq!(
                said.contains("lib/part.dart was not fixed, because dart would also change"),
                asked == "lib/part.dart",
                "{said}"
            );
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
        let (_dir, root) = tree(&files);
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
        drop(rasp(&root, &dart, &["lint", "--fix", "."]));
        assert!(read("lib/library.dart").contains("import 'c.dart';"));
        assert!(read("lib/part.dart").contains("C x = make()"));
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
        let pubspec = format!("{}dependencies:\n  {dependency}\n", PUBSPEC.1);
        let (_dir, root) = tree(&[
            ("app/pubspec.yaml", &pubspec),
            ("app/analysis_options.yaml", options),
            ("app/lib/main.dart", source),
            ("tool/pubspec.yaml", PUBSPEC.1),
            ("tool/analysis_options.yaml", options),
            ("tool/lib/tool.dart", "Object made() => new Object();\n"),
        ]);
        let output = rasp(&root, &dart, &["lint", "--fix", "."]);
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
        let pubspec = PUBSPEC.1.replace("demo", name);
        format!("{pubspec}dependencies:\n  {dependency}\n")
    };
    let (_dir, root) = tree(&[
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
    let output = rasp(&root, &dart, &["lint", "--fix", "."]);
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
    let (_dir, root) = tree(&[
        PUBSPEC,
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
    drop(rasp(&root, &dart, &["lint", "--fix", "."]));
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
    let connected = "echo '{\"event\":\"server.connected\"}'; read -r line";
    for (server, reason) in [
        ("exit 3", "ended before it answered"),
        ("sleep 60 & exit 3", "ended before it answered"),
        (
            "setsid sleep 60 > /dev/null & exit 3",
            "ended before it answered",
        ),
        (
            &*format!("{connected}; echo '{{\"id\":\"1\"}}'; echo oops >&2; exit 0"),
            "oops",
        ),
        (
            &*format!("{connected}; echo 'not json'; sleep 60"),
            "timed out after 4s",
        ),
        (
            &*format!(
                "{connected}; echo '{{\"id\":\"1\",\"error\":{{\"message\":\"no such request\"}}}}'; sleep 60"
            ),
            "no such request",
        ),
    ] {
        let (_dir, root) = tree(&[
            PUBSPEC,
            ("lib/main.dart", source),
            ("rasp.toml", "[limits]\ntimeout = 4\n"),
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
        let output = rasp(&root, &dart, &["lint", "--fix", "."]);
        assert!(started.elapsed().as_secs() < 30, "{server}");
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
        files.extend([(pubspec.as_str(), PUBSPEC.1), (lib.as_str(), source)]);
    }
    let (_dir, root) = tree(&files);
    let outside = tempfile::tempdir().unwrap();
    let dart = outside.path().join("dart");
    let asked = outside.path().join("asked");
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = language-server ] || exit 0\necho >> {}\nsleep 60\n",
        asked.display()
    );
    std::fs::write(&dart, script).unwrap();
    std::fs::set_permissions(&dart, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = rasp(&root, &dart, &["lint", "--fix", "."]);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("dart fix failed in p0 and 7 more packages: dart timed out"),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(asked).unwrap(), "\n");
}

#[cfg(unix)]
#[test]
fn a_package_the_server_dies_on_does_not_keep_the_others_from_their_fixes() {
    let outside = tempfile::tempdir().unwrap();
    let answer = r#"case "$line" in
    *p2/lib*) echo "gone at p2" >&2; exit 3 ;;
    *) if [ -n "$answered" ]; then reply; else answered=1; edits=""
         for name in p0 p1 p3; do
           case "$line" in *"$name/lib"*)
             edits="$edits,{\"file\":\"$PWD/$name/lib/a.dart\",\"edits\":[{\"offset\":14,\"length\":4,\"replacement\":\"\"}]}" ;;
           esac
         done
         reply ",\"result\":{\"edits\":[${edits#,}]}"; fi ;;
    esac"#;
    let dart = server(outside.path(), answer);
    let source = "Object a() => new Object();\n";
    let packages: Vec<(String, String)> = (0..4)
        .map(|n| (format!("p{n}/pubspec.yaml"), format!("p{n}/lib/a.dart")))
        .collect();
    let files: Vec<(&str, &str)> = packages
        .iter()
        .flat_map(|(pubspec, lib)| [(pubspec.as_str(), PUBSPEC.1), (lib.as_str(), source)])
        .collect();
    let (_dir, root) = tree(&files);
    let output = rasp(&root, &dart, &["lint", "--fix", "."]);
    let said = String::from_utf8_lossy(&output.stderr);
    for (index, (_, lib)) in packages.iter().enumerate() {
        let text = std::fs::read_to_string(root.join(lib)).unwrap();
        assert_eq!(text.contains("new "), index == 2, "{lib}: {output:?}");
    }
    assert!(said.contains("dart fix failed in p2: "), "{said}");
    assert!(said.contains("gone at p2"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_file_saved_meanwhile_does_not_keep_the_others_from_their_fixes() {
    let outside = tempfile::tempdir().unwrap();
    let edit =
        r#"{\"file\":\"NAME\",\"edits\":[{\"offset\":14,\"length\":4,\"replacement\":\"\"}]}"#;
    let both = ["$file", "$PWD/lib/b.dart"]
        .map(|name| edit.replace("NAME", name))
        .join(",");
    let answer = format!(
        "if [ -n \"$answered\" ]; then reply; else answered=1; echo '// saved' >> \"$PWD/lib/b.dart\"; reply \",\\\"result\\\":{{\\\"edits\\\":[{both}]}}\"; fi"
    );
    let dart = server(outside.path(), &answer);
    let source = "Object a() => new Object();\n";
    let (_dir, root) = tree(&[PUBSPEC, ("lib/a.dart", source), ("lib/b.dart", source)]);
    let output = rasp(&root, &dart, &["lint", "--fix", "."]);
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap();
    assert_eq!(
        read("lib/a.dart"),
        "Object a() => Object();\n",
        "{output:?}"
    );
    assert_eq!(read("lib/b.dart"), format!("{source}// saved\n"));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("b.dart: the file changed while rasp was running"),
        "{said}"
    );
}

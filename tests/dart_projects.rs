use std::path::Path;
use std::process::{Command, Output};

const WIDE: &str = "void main() {\n  callOfSomeFunction(argumentNumberOne, argumentNumberTwo, argumentNumberThree);\n}\n";
const PACKAGES: &str = ".dart_tool/package_config.json";

fn write(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_CACHE_DIR", root.join("../cache"))
        .env("PATH", "")
        .env_remove("RASP_DART")
        .output()
        .unwrap()
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned() + &String::from_utf8_lossy(&output.stdout)
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("my app"), files);
    dir
}

#[test]
fn a_fresh_clone_is_formatted_like_a_project_with_packages() {
    let options = "include: package:strict/all.yaml\nformatter:\n  page_width: 120\n  trailing_commas: preserve\n";
    let list = "final a = [\n  1,\n  2,\n];\n";
    let dir = project(&[
        ("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.8.0\n"),
        ("analysis_options.yaml", options),
        ("lib/wide.dart", WIDE),
        ("lib/list.dart", list),
        (
            "other/pubspec.yaml",
            "name: other\nenvironment:\n  sdk: ^3.8.0\n",
        ),
        ("other/analysis_options.yaml", options),
        ("other/lib/wide.dart", WIDE),
    ]);
    let root = dir.path().join("my app");
    let fresh = rasp(&root, &["fmt"]);
    assert!(fresh.status.success(), "{}", said(&fresh));
    for name in ["lib/wide.dart", "other/lib/wide.dart"] {
        assert_eq!(std::fs::read_to_string(root.join(name)).unwrap(), WIDE);
    }
    assert_eq!(
        std::fs::read_to_string(root.join("lib/list.dart")).unwrap(),
        list
    );
    let text = said(&fresh);
    assert_eq!(text.matches("package:strict/all.yaml").count(), 1, "{text}");
    assert!(text.contains("dart pub get"), "{text}");
    write(
        &root,
        &[
            (
                "strict/lib/all.yaml",
                "linter:\n  rules: [empty_statements]\n",
            ),
            (
                PACKAGES,
                r#"{"configVersion":2,"packages":[
                    {"name":"app","rootUri":"../","packageUri":"lib/","languageVersion":"3.8"},
                    {"name":"strict","rootUri":"../strict","packageUri":"lib/","languageVersion":"3.8"}]}"#,
            ),
        ],
    );
    let resolved = rasp(&root, &["fmt", "--check", "lib", "other"]);
    let text = said(&resolved);
    assert!(resolved.status.success(), "{text}");
    assert!(!text.contains("package:strict"), "{text}");
}

#[test]
fn a_damaged_list_of_packages_does_not_change_the_style() {
    let old = "void main() {\n  callOfSomeFunction(\n      argumentNumberOne, argumentNumberTwo, argumentNumberThree, argument4);\n}\n";
    for packages in [
        "{\"configVersion\":2,",
        r#"{"configVersion":2,"packages":[]}"#,
    ] {
        let dir = project(&[
            ("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.0.0\n"),
            (PACKAGES, packages),
            ("lib/a.dart", old),
        ]);
        let root = dir.path().join("my app");
        let output = rasp(&root, &["fmt", "--check", "lib"]);
        let text = said(&output);
        assert!(output.status.success(), "{text}");
        let damaged = !packages.ends_with("]}");
        assert_eq!(
            text.contains("package_config.json cannot be read"),
            damaged,
            "{text}"
        );
    }
}

#[test]
fn deeply_nested_types_take_no_time() {
    let source = format!("{}int{} x;\n", "A<(".repeat(40), ",)>".repeat(40));
    let dir = project(&[
        ("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.8.0\n"),
        ("lib/a.dart", &source),
    ]);
    let root = dir.path().join("my app");
    let start = std::time::Instant::now();
    for args in [&["fmt"][..], &["lint"]] {
        let output = rasp(&root, args);
        let text = said(&output);
        assert!(output.status.success(), "{text}");
    }
    assert!(start.elapsed().as_secs() < 20);
    let formatted = std::fs::read_to_string(root.join("lib/a.dart")).unwrap();
    assert_ne!(formatted, source);
    let plain = |text: &str| text.split_whitespace().collect::<String>();
    assert_eq!(
        plain(&formatted).replace(",)", ")"),
        plain(&source).replace(",)", ")")
    );
}

#[test]
fn columns_are_counted_like_dart_analyze_counts_them() {
    let dir = project(&[
        ("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.8.0\n"),
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - unnecessary_new\n",
        ),
        (
            "lib/found.dart",
            "\u{feff}var a = new Object();\nvar s = \"\u{1f600}\"; var b = new Object();\n",
        ),
        ("lib/broken.dart", "\u{feff}var a = ;\n"),
        (
            "lib/wide.dart",
            "var a = 1;\nvar s = \"\u{1f600}\"; var b = ;\n",
        ),
    ]);
    let root = dir.path().join("my app");
    let output = rasp(&root, &["lint", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut places: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| format!("{} {}:{}", found["path"], found["line"], found["column"]))
        .collect();
    places.sort();
    assert_eq!(
        places,
        [
            r#""lib/broken.dart" 1:9"#,
            r#""lib/found.dart" 1:9"#,
            r#""lib/found.dart" 2:23"#,
            r#""lib/wide.dart" 2:23"#,
        ]
    );
    let text = said(&rasp(&root, &["fmt"]));
    assert!(text.contains("line 1, column 9: "), "{text}");
    assert!(text.contains("line 2, column 23: "), "{text}");
}

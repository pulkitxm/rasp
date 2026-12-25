use std::path::Path;
use std::process::{Command, Output};

const WIDE: &str = "void main() {\n  callOfSomeFunction(argumentNumberOne, argumentNumberTwo, argumentNumberThree);\n}\n";
const WITHOUT_SDK: i32 = 2;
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
    for (args, code) in [(["fmt"], 0), (["lint"], WITHOUT_SDK)] {
        let output = rasp(&root, &args);
        assert_eq!(output.status.code(), Some(code), "{}", said(&output));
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
fn types_that_repeat_themselves_take_no_time() {
    let pairs = |name: &str| -> String {
        let pair = |index: usize| {
            let last = index - 1;
            format!("typedef {name}{index} = ({name}{last}, {name}{last});\n")
        };
        let first = format!("typedef {name}0 = int;\n");
        first + &(1..40).map(pair).collect::<String>()
    };
    let source = format!(
        "typedef F = List<F>;\ntypedef G = List<G>;\n{}{}\nclass A {{\n  F a;\n  X39 b;\n  A(G this.a, Y39 this.b);\n}}\n",
        pairs("X"),
        pairs("Y")
    );
    let dir = project(&[
        ("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.8.0\n"),
        (
            "analysis_options.yaml",
            "linter:\n  rules: [type_init_formals]\n",
        ),
        ("lib/a.dart", &source),
    ]);
    let start = std::time::Instant::now();
    let output = rasp(&dir.path().join("my app"), &["lint", "--no-cache"]);
    let text = said(&output);
    assert_eq!(output.status.code(), Some(WITHOUT_SDK), "{text}");
    assert!(text.contains("`type_init_formals`"), "{text}");
    assert!(start.elapsed().as_secs() < 10);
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

fn findings(root: &Path) -> (Vec<String>, String) {
    let output = rasp(root, &["lint", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut found: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| {
            let text = |key: &str| found[key].as_str().unwrap().to_owned();
            format!("{} {}", text("path"), text("rule"))
        })
        .collect();
    found.sort();
    (found, String::from_utf8_lossy(&output.stderr).into_owned())
}

#[test]
fn print_is_reported_only_when_it_is_the_one_of_dart() {
    let call = "void main() {\n  print(1);\n}\n";
    let with = |directives: &str| format!("{directives}\n\n{call}");
    let files = [
        ("exported", with("import 'all.dart';")),
        ("by_package", with("import 'package:app/all.dart';")),
        ("by_path", with("import 'package:sister/log.dart';")),
        ("hidden", with("import 'all.dart' hide print;")),
        ("shown", with("import 'all.dart' show log;")),
        ("prefixed", with("import 'all.dart' as all;")),
        ("some", with("import 'some.dart';")),
        ("a_part", with("part of 'library.dart';")),
        ("a_named_part", with("part of named;")),
        ("known", with("import 'package:http/http.dart';")),
        ("flutter", with("import 'package:flutter/material.dart';")),
        ("unknown", with("import 'package:not_installed/a.dart';")),
        (
            "other",
            with("import 'package:not_installed/a.dart' show b;"),
        ),
    ];
    let files: Vec<(String, String)> = files
        .into_iter()
        .map(|(name, text)| (format!("lib/{name}.dart"), text))
        .collect();
    let mut all = vec![
        (
            "pubspec.yaml",
            "name: app\nenvironment:\n  sdk: ^3.8.0\ndependencies:\n  sister:\n    path: ../sister\n",
        ),
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - avoid_print\n",
        ),
        ("lib/all.dart", "export 'src/print.dart';\n"),
        ("lib/some.dart", "export 'src/print.dart' show log;\n"),
        (
            "lib/src/print.dart",
            "part 'print_part.dart';\n\nvoid log() {}\n",
        ),
        (
            "lib/src/print_part.dart",
            "part of 'print.dart';\n\nvoid print(Object? value) {}\n",
        ),
        (
            "lib/library.dart",
            "import 'all.dart';\n\npart 'a_part.dart';\n",
        ),
        (
            "lib/named.dart",
            "library named;\n\nimport 'all.dart';\n\npart 'a_named_part.dart';\n",
        ),
        ("../sister/lib/log.dart", "void print(Object? value) {}\n"),
    ];
    all.extend(
        files
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str())),
    );
    let dir = project(&all);
    let (found, said) = findings(&dir.path().join("my app"));
    let expected = [
        "flutter", "hidden", "known", "other", "prefixed", "shown", "some",
    ]
    .map(|name| format!("lib/{name}.dart dart/avoid_print"));
    assert_eq!(found, expected, "{said}");
    assert_eq!(said.matches("`avoid_print`").count(), 1, "{said}");
}

#[test]
fn the_rules_of_a_lint_set_follow_the_version_of_the_project() {
    let project = |constraint: &str, lock: &str| {
        let pubspec = format!(
            "name: app\nenvironment:\n  sdk: ^3.8.0\ndev_dependencies:\n  lints: {constraint}\n"
        );
        let dir = project(&[
            ("pubspec.yaml", &pubspec),
            ("pubspec.lock", lock),
            (
                "analysis_options.yaml",
                "include: package:lints/recommended.yaml\n",
            ),
            ("lib/app.dart", "library app;\n"),
        ]);
        findings(&dir.path().join("my app"))
    };
    let rule = "unnecessary_library_name";
    let lock = "packages:\n  lints:\n    source: hosted\n    version: \"4.0.0\"\n";
    let (old, said) = project("^4.0.0", "");
    assert!(old.is_empty() && !said.contains(rule), "{old:?} {said}");
    let (new, said) = project("^5.0.0", "");
    assert_eq!(new, [format!("lib/app.dart dart/{rule}")], "{said}");
    let (either, said) = project(">=4.0.0 <6.0.0", "");
    assert!(
        either.is_empty() && said.contains(rule),
        "{either:?} {said}"
    );
    let (locked, said) = project(">=4.0.0 <6.0.0", lock);
    assert!(
        locked.is_empty() && !said.contains(rule),
        "{locked:?} {said}"
    );
}

#[test]
fn a_dart_file_that_needs_too_many_rounds_is_named() {
    let nested = |depth| {
        let (open, close) = ("a == null ? ".repeat(depth), " : a".repeat(depth));
        format!("int? f(int? a) => {open}1{close};\n")
    };
    let dir = project(&[
        ("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.8.0\n"),
        (
            "analysis_options.yaml",
            "linter:\n  rules:\n    - prefer_if_null_operators\n",
        ),
        ("lib/deep.dart", &nested(150)),
        ("lib/flat.dart", &nested(3)),
    ]);
    let root = dir.path().join("my app");
    let output = rasp(&root, &["lint", "--fix"]);
    let text = said(&output);
    let deep = std::fs::read_to_string(root.join("lib/deep.dart")).unwrap();
    assert_eq!(deep, nested(150));
    let flat = std::fs::read_to_string(root.join("lib/flat.dart")).unwrap();
    assert_eq!(flat, "int? f(int? a) => a ?? (a ?? (a ?? 1));\n");
    let named = "lib/deep.dart was not fixed, because its fixes need too many rounds";
    assert_eq!(text.matches(named).count(), 1, "{text}");
    assert_eq!(output.status.code(), Some(WITHOUT_SDK), "{text}");
}

#[test]
fn findings_are_fixed_without_a_dart_sdk() {
    let rules = "linter:\n  rules:\n    - curly_braces_in_flow_control_structures\n    - prefer_conditional_assignment\n    - unnecessary_new\n    - unnecessary_this\nanalyzer:\n  exclude: [lib/excluded.dart]\n";
    let new = "f() => new A();\n";
    let files = [
        (
            "lib/marks.dart",
            "\u{feff}f(a) {\r\n  if (a)\r\n    print('\u{e9}\u{1f600}'); // \u{e9}\r\n  /* \u{1f600} */ new A();\r\n}",
            "\u{feff}f(a) {\r\n  if (a) {\r\n    print('\u{e9}\u{1f600}'); // \u{e9}\r\n  }\r\n  /* \u{1f600} */ A();\r\n}",
        ),
        (
            "lib/overlap.dart",
            "class A {\n  Object? x;\n  f() {\n    if (this.x == null) this.x = new B(new C());\n  }\n}\n",
            "class A {\n  Object? x;\n  f() {\n    x ??= B(C());\n  }\n}\n",
        ),
        ("lib/broken.dart", "f() => new A()\n", "f() => new A()\n"),
        ("lib/excluded.dart", new, new),
        ("lib/made.g.dart", new, new),
        (
            "lib/ignored.dart",
            "// ignore: unnecessary_new\nf() => new A();\n",
            "// ignore: unnecessary_new\nf() => new A();\n",
        ),
    ];
    let dir = project(&[
        ("pubspec.yaml", "name: app\nenvironment:\n  sdk: ^3.8.0\n"),
        ("analysis_options.yaml", rules),
        ("lib/locked.dart", new),
    ]);
    let root = dir.path().join("my app");
    for (name, before, _) in files {
        write(&root, &[(name, before)]);
    }
    let locked = root.join("lib/locked.dart");
    let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&locked, permissions).unwrap();
    let is_locked = std::fs::OpenOptions::new()
        .write(true)
        .open(&locked)
        .is_err();
    for _ in 0..2 {
        let text = said(&rasp(&root, &["lint", "--fix"]));
        for (name, _, after) in files {
            let fixed = std::fs::read_to_string(root.join(name)).unwrap();
            assert_eq!(fixed, after, "{name}\n{text}");
        }
        assert_eq!(text.contains("locked.dart"), is_locked, "{text}");
    }
    let fixed = std::fs::read_to_string(&locked).unwrap();
    assert_eq!(fixed == new, is_locked);
}

#[test]
fn a_dart_file_that_only_some_versions_leave_out_fails_lint_and_is_named() {
    let dir = project(&[
        (
            "pubspec.yaml",
            "name: app\nenvironment:\n  sdk: ^3.8.0\ndev_dependencies:\n  supabase_lints: ^0.1.0\n",
        ),
        (
            "analysis_options.yaml",
            "include: package:supabase_lints/analysis_options.yaml\n",
        ),
        ("build/a.dart", "void main( {\n"),
        ("lib/b.dart", "void main() {}\n"),
    ]);
    let root = dir.path().join("my app");
    for args in [
        &["lint"][..],
        &["lint", "--fix"],
        &["lint", "build/a.dart"],
        &["lint", "--output-format", "json"],
    ] {
        let output = rasp(&root, args);
        let text = said(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?} {text}");
        assert!(text.contains("build/a.dart"), "{args:?} {text}");
        assert!(text.contains("run `dart pub get`"), "{args:?} {text}");
    }
    let output = rasp(&root, &["lint", "lib"]);
    let text = said(&output);
    assert_eq!(output.status.code(), Some(WITHOUT_SDK), "{text}");
    assert!(!text.contains("build/a.dart"), "{text}");
}

#![expect(clippy::unwrap_used, reason = "a test stops at the first problem")]

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use rasp_dart::config::ConfigCache;
use rasp_dart::lint::{Libraries, lint};
use rasp_write::watched_time;

const CASES: &str = include_str!("names.txt");

struct Case<'a> {
    name: &'a str,
    rule: &'a str,
    files: Vec<(&'a str, String)>,
    found: BTreeSet<String>,
    is_uncertain: bool,
}

fn cases() -> Vec<Case<'static>> {
    let mut cases: Vec<Case<'_>> = Vec::new();
    for line in CASES.lines() {
        if let Some((rule, name)) = line
            .strip_prefix("=== ")
            .and_then(|head| head.split_once(" | "))
        {
            cases.push(Case {
                name,
                rule,
                files: Vec::new(),
                found: BTreeSet::new(),
                is_uncertain: false,
            });
            continue;
        }
        let case = cases.last_mut().unwrap();
        if let Some(path) = line.strip_prefix("--- ") {
            case.files.push((path, String::new()));
        } else if let Some(found) = line.strip_prefix(">>> ") {
            _ = case.found.insert(found.to_owned());
        } else if line == "???" {
            case.is_uncertain = true;
        } else {
            let source = &mut case.files.last_mut().unwrap().1;
            source.push_str(&line.replace("<BOM>", "\u{feff}"));
            source.push('\n');
        }
    }
    cases
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_rule_that_cannot_know_what_a_name_means_says_so() {
    let cases = cases();
    assert!(cases.len() >= 20);
    for case in cases {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        write(
            &root,
            "pubspec.yaml",
            "name: app\nenvironment:\n  sdk: ^3.14.0\n",
        );
        let options = format!("linter:\n  rules: [{}]\n", case.rule);
        write(&root, "analysis_options.yaml", &options);
        for (path, source) in &case.files {
            write(&root, path, source);
        }
        let cache = ConfigCache::default();
        let libraries = Libraries::default();
        let mut found = BTreeSet::new();
        let mut is_uncertain = false;
        for (name, source) in case
            .files
            .iter()
            .filter(|(name, _)| name.ends_with(".dart"))
        {
            let path = root.join(name);
            let settings = cache.settings(&path).unwrap();
            let linted = lint(source, &path, &settings.options, &settings, &libraries).unwrap();
            is_uncertain |= linted.uncertain.contains(case.rule);
            for finding in linted.findings {
                assert_eq!(finding.rule, case.rule, "{}", case.name);
                _ = found.insert(format!("{name}:{}:{}", finding.line, finding.column));
            }
        }
        assert_eq!(found, case.found, "{}: {}", case.rule, case.name);
        assert_eq!(
            is_uncertain, case.is_uncertain,
            "{}: {}",
            case.rule, case.name
        );
    }
}

fn count(rules: &str, source: &str) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let pubspec = "name: app\nenvironment:\n  sdk: ^3.14.0\n";
    write(&root, "pubspec.yaml", pubspec);
    let options = format!("linter:\n  rules: [{rules}]\n");
    write(&root, "analysis_options.yaml", &options);
    write(&root, "a.dart", source);
    let path = root.join("a.dart");
    let settings = ConfigCache::default().settings(&path).unwrap();
    let mut options = settings.options.clone();
    options.deadline = watched_time().checked_add(Duration::from_secs(20));
    let linted = lint(source, &path, &options, &settings, &Libraries::default()).unwrap();
    linted.findings.len()
}

fn repeated(start: &str, end: &str, line: impl Fn(usize) -> String) -> String {
    let lines: String = (0..10_000).map(line).collect();
    format!("{start}{lines}{end}")
}

#[test]
fn a_class_with_many_fields_takes_no_longer_than_its_size() {
    let rules = "unnecessary_getters_setters, unnecessary_this, recursive_getters";
    let source = repeated("class A {\n", "}\n", |index| {
        format!(
            "  int _x{index};\n  int get x{index} => _x{index};\n  set x{index}(int v) => _x{index} = v;\n  int m{index}() => this.x{index};\n"
        )
    });
    assert_eq!(count(rules, &source), 20_000);
}

#[test]
fn a_constructor_with_many_parameters_takes_no_longer_than_its_size() {
    let rules = "avoid_field_initializers_in_const_classes, avoid_positional_boolean_parameters, avoid_unused_constructor_parameters, deprecated_consistency, library_private_types_in_public_api, prefer_asserts_in_initializer_lists, prefer_initializing_formals, type_annotate_public_apis";
    let fields = repeated("class A {\n", "", |index| {
        format!("  final int f{index};\n")
    });
    let parameters = repeated("", "", |index| format!("this.f{index}, "));
    let asserts = repeated("", "", |index| format!("    assert(f{index} > 0);\n"));
    let source = format!("{fields}  A({parameters}) {{\n{asserts}  }}\n}}\n");
    assert_eq!(count(rules, &source), 10_000);

    let parameters = repeated("", "", |index| format!("int f{index}, "));
    let values = repeated("", "", |index| format!("f{index} = f{index}, "));
    let values = values.trim_end_matches(", ");
    let source = format!("{fields}  A({parameters}) : {values};\n}}\n");
    assert_eq!(count(rules, &source), 10_000);

    let parameters = repeated("", "", |index| format!("final int f{index}, "));
    let fields = repeated("", "", |index| format!("  final g{index} = f{index};\n"));
    let source = format!("class const A({parameters}) {{\n{fields}}}\n");
    assert_eq!(count(rules, &source), 0);

    let supers = "avoid_positional_boolean_parameters, library_private_types_in_public_api, always_put_required_named_parameters_first";
    let parameters = repeated("", "", |index| format!("super.f{index}, "));
    let source = format!("{source}class B extends A {{\n  B({parameters});\n}}\n");
    assert_eq!(count(supers, &source), 0);
}

#[test]
fn many_uses_of_a_name_take_no_longer_than_their_size() {
    let rules = "no_literal_bool_comparisons, prefer_final_locals, prefer_function_declarations_over_variables";
    let uses = |index| format!("  if (x == true) f({index});\n");
    let source = repeated("void f(int a, [bool x = true]) {\n", "}\n", uses);
    assert_eq!(count(rules, &source), 10_000);

    let variables = repeated("", "", |index| format!("a{index} = true, "));
    let variables = variables.trim_end_matches(", ");
    let uses = repeated("", "", |index| format!("  if (a{index} == true) f();\n"));
    let source = format!("bool {variables};\nvoid f() {{\n{uses}}}\n");
    assert_eq!(count(rules, &source), 10_000);
    let source = format!("void f() {{\n  bool {variables};\n{uses}}}\n");
    assert_eq!(count(rules, &source), 10_001);

    let functions = |index| format!("  var c{index} = () {{}};\n");
    let source = repeated("void f() {\n", "}\n", functions);
    assert_eq!(count(rules, &source), 20_000);

    let variables = repeated("", "", |index| format!("a{index}, "));
    let source = format!("void f(List<int> x) {{\n  for (var [{variables}] in [x]) {{}}\n}}\n");
    assert_eq!(count(rules, &source), 10_000);
}

#[test]
fn long_chains_of_types_take_no_longer_than_their_size() {
    let rules = "avoid_catching_errors, avoid_setters_without_getters, avoid_void_async, prefer_void_to_null, public_member_api_docs, unnecessary_overrides";
    let source = repeated("class A0 {}\n", "", |index| {
        let next = index + 1;
        format!(
            "class A{next} extends A{index} {{\n  set x{index}(int a) {{}}\n  m{index}() async {{}}\n}}\n"
        )
    });
    assert_eq!(count(rules, &source), 10_000);

    let source = repeated("typedef T0 = Error;\n", "", |index| {
        let next = index + 1;
        format!("typedef T{next} = T{index};\nvoid f{index}() {{\n  try {{}} on T{next} {{}}\n}}\n")
    });
    assert_eq!(count(rules, &source), 10_000);
}

#[test]
fn constants_that_double_take_no_longer_than_their_size() {
    let source = repeated("const int a0 = 0;\n", "", |index| {
        format!("const int a{} = a{index} + a{index};\n", index + 1)
    });
    let source = format!("{source}final int v = 1 << a9000;\nfinal int w = 1 << a2;\n");
    assert_eq!(count("prefer_const_declarations", &source), 1);
}

#[test]
fn members_of_many_types_take_no_longer_than_their_size() {
    let rules = "avoid_setters_without_getters, avoid_void_async, unnecessary_overrides";
    let list = |before: &str| {
        let types = repeated("", "", |index| format!("{before}{index}, "));
        types.trim_end_matches(", ").to_owned()
    };
    let overrides = |name: &str| {
        repeated("", "", |index| {
            format!("  @override\n  int get {name}{index} => super.{name}{index};\n")
        })
    };
    for name in ["g", "_g"] {
        let mixins = repeated("", "", |index| {
            format!("mixin M{index} {{\n  int get {name}{index} => 1;\n}}\n")
        });
        let body = overrides(name);
        let source = format!("{mixins}class A with {} {{\n{body}}}\n", list("M"));
        assert_eq!(count(rules, &source), 10_000);
    }

    let chain = repeated("class A0 {}\n", "", |index| {
        let next = index + 1;
        format!("class A{next} extends A{index} {{\n  int get g{index} => 1;\n}}\n")
    });
    let body = overrides("g");
    let source = format!("{chain}class B extends A10000 {{\n{body}}}\n");
    assert_eq!(count(rules, &source), 10_000);

    let interfaces = repeated("abstract class B {}\n", "", |index| {
        format!("abstract class I{index} implements B {{\n  void g{index}();\n}}\n")
    });
    let body = repeated("", "", |index| format!("  g{index}() async {{}}\n"));
    let source = format!(
        "{interfaces}class A implements {} {{\n{body}}}\n",
        list("I")
    );
    assert_eq!(count(rules, &source), 10_000);

    let chain = repeated("class A0 {}\n", "", |index| {
        let next = index + 1;
        format!(
            "class A{next} extends A{index} {{\n  set g(int a) {{}}\n  m() async {{}}\n  n() async {{}}\n}}\n"
        )
    });
    assert_eq!(count(rules, &chain), 1);
}

#[test]
fn many_variables_of_one_loop_take_no_longer_than_their_size() {
    let rules = "no_literal_bool_comparisons, use_is_even_rather_than_modulo";
    let uses = |name: &str| {
        repeated("", "", |index| {
            format!("    if ({name}{index} % 2 == 0) f({name}{index} == 1);\n")
        })
    };
    let names = repeated("", "", |index| format!("int a{index}, "));
    let body = uses("a");
    for (start, end) in [("for (final [", "] in x)"), ("if (x case [", "])")] {
        let source = format!("void f(Object x) {{\n  {start}{names}{end} {{\n{body}  }}\n}}\n");
        assert_eq!(count(rules, &source), 10_000);
    }
    let names = repeated("", "", |index| format!("a{index} = 0, "));
    let names = names.trim_end_matches(", ");
    let source = format!("void f(Object x) {{\n  for (int {names}; a0 < 1;) {{\n{body}  }}\n}}\n");
    assert_eq!(count(rules, &source), 10_000);
    let source =
        format!("class A {{\n  final int {names};\n  void f(Object x) {{\n{body}  }}\n}}\n");
    assert_eq!(count(rules, &source), 10_000);
}

#[test]
fn many_imports_take_no_longer_than_their_size() {
    let rules = "avoid_positional_boolean_parameters, avoid_print, prefer_void_to_null";
    let core = "import 'dart:core';\n";
    let own = repeated(core, "", |index| {
        format!("import 'dart:core' as c{index};\n")
    });
    let uses = repeated("", "", |index| {
        format!("c{index}.Null f{index}(c{index}.bool a, c{index}.bool b) => null;\n")
    });
    assert_eq!(count(rules, &format!("{own}{uses}")), 20_000);

    let shared = repeated(core, "", |_| "import 'dart:core' as c;\n".to_owned());
    let uses = repeated("", "", |index| {
        format!("c.Null f{index}(c.bool a, c.bool b) => c.print(1);\n")
    });
    assert_eq!(count(rules, &format!("{shared}{uses}")), 30_000);

    let hidden = repeated("", "", |index| {
        format!("import 'dart:core' hide X{index}, bool;\n")
    });
    let uses = repeated("", "", |index| {
        format!("void f{index}(int a, bool b) => print(a);\n")
    });
    assert_eq!(count(rules, &format!("{hidden}{uses}")), 10_000);

    let names = repeated("", "", |index| format!("X{index}, "));
    let names = names.trim_end_matches(", ");
    let uses = repeated("", "", |index| {
        format!("Null f{index}(bool a, bool b) => null;\n")
    });
    let source = format!("import 'dart:core' hide {names};\n{uses}");
    assert_eq!(count(rules, &source), 20_000);
}

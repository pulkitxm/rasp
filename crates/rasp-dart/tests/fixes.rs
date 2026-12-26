#![expect(clippy::unwrap_used, reason = "a test stops at the first problem")]

use rasp_dart::config::ConfigCache;
use rasp_dart::lint::{Libraries, fix, lint};
use rasp_dart::{Error, Result};

const CASES: &str = include_str!("fixes.txt");
const PACKAGES: &str = r#"{"configVersion":2,"packages":[{"name":"t","rootUri":"../","packageUri":"lib/","languageVersion":"3.12"}]}"#;

struct Project(tempfile::TempDir);

impl Project {
    fn new(rules: &str) -> Self {
        let project = Self(tempfile::tempdir().unwrap());
        project.write("pubspec.yaml", "name: t\nenvironment:\n  sdk: ^3.12.0\n");
        project.write(".dart_tool/package_config.json", PACKAGES);
        let options = format!("linter:\n  rules: [{rules}]\n");
        project.write("analysis_options.yaml", &options);
        project.write("lib/src/one.dart", "int one = 1;\n");
        project.write("lib/part.dart", "part of some;\n");
        project
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.0.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn fixed(&self, name: &str, source: &str) -> String {
        self.try_to_fix(name, source).unwrap()
    }

    fn try_to_fix(&self, name: &str, source: &str) -> Result<String> {
        self.write(name, source);
        let path = self.0.path().join(name);
        let settings = ConfigCache::default().settings(&path).unwrap();
        let libraries = Libraries::default();
        fix(source, &path, &settings.options, &settings, &libraries)
    }

    fn findings(&self, name: &str, source: &str) -> usize {
        self.write(name, source);
        let path = self.0.path().join(name);
        let settings = ConfigCache::default().settings(&path).unwrap();
        let libraries = Libraries::default();
        let linted = lint(source, &path, &settings.options, &settings, &libraries).unwrap();
        linted.findings.len()
    }
}

fn fixed(rules: &str, source: &str) -> String {
    let project = Project::new(rules);
    let once = project.fixed("lib/a.dart", source);
    assert_eq!(project.fixed("lib/a.dart", &once), once);
    once
}

#[test]
fn every_rule_fixes_its_cases() {
    let mut count = 0;
    let mut wrong = Vec::new();
    let cases = CASES.replace("<SPACE>", " ");
    for case in cases.split("=== ").skip(1) {
        let (head, texts) = case.split_once('\n').unwrap();
        let (rule, path) = head.split_once(" | ").unwrap();
        let at = texts.find("\n=>\n").unwrap() + 1;
        let (before, after) = (&texts[..at], &texts[at + 3..]);
        let project = Project::new(rule);
        let fixed = project.fixed(path, before);
        let again = project.fixed(path, after);
        let has_fewer = project.findings(path, after) < project.findings(path, before);
        if fixed != after || again != after || has_fewer != (before != after) {
            wrong.push(format!("{rule} {path}\n{fixed}"));
        }
        count += 1;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(count > 40);
}

#[test]
fn line_endings_and_the_byte_order_mark_stay() {
    let rules = "unnecessary_new, curly_braces_in_flow_control_structures, slash_for_doc_comments";
    assert_eq!(
        fixed(
            rules,
            "\u{feff}/**\r\n * \u{e9}\u{1f600}\r\n */\r\nf(bool a) {\r\n  if (a)\r\n    new A('\u{1f600}'); // \u{e9}\r\n}\r\n\r\nvar x = new A();"
        ),
        "\u{feff}/// \u{e9}\u{1f600}\r\nf(bool a) {\r\n  if (a) {\r\n    A('\u{1f600}'); // \u{e9}\r\n  }\r\n}\r\n\r\nvar x = A();"
    );
}

#[test]
fn findings_that_overlap_are_fixed_one_after_the_other() {
    assert_eq!(
        fixed(
            "unnecessary_const, unnecessary_new, unnecessary_this, prefer_conditional_assignment",
            "class A {\n  Object? x;\n  f() {\n    if (this.x == null) this.x = new B(const C(const D()));\n  }\n}\n"
        ),
        "class A {\n  Object? x;\n  f() {\n    x ??= B(const C(D()));\n  }\n}\n"
    );
    assert_eq!(
        fixed(
            "curly_braces_in_flow_control_structures",
            "f(a) {\n  while (a)\n    while (a)\n      while (a)\n        f(a);\n}\n"
        )
        .matches('{')
        .count(),
        4
    );
    let nothing = fixed(
        "avoid_init_to_null, prefer_final_locals",
        "f() {\n  int? a = null;\n  dynamic b = null;\n  print([a, b]);\n}\n",
    );
    for (name, ty) in [("a", "int?"), ("b", "dynamic")] {
        assert!(
            !nothing.contains(&format!("final {ty} {name};")),
            "{nothing}"
        );
    }
    let strings = |between: &str| format!("var a = {};\n", vec!["'b'"; 300].join(between));
    assert_eq!(
        fixed("prefer_adjacent_string_concatenation", &strings(" + ")),
        strings(" ")
    );
    let numbers: Vec<String> = (0..150).map(|number| number.to_string()).collect();
    assert_eq!(
        fixed(
            "prefer_inlined_adds",
            &format!("var a = <int>[]..add({});\n", numbers.join(")..add("))
        ),
        format!("var a = <int>[{}];\n", numbers.join(", "))
    );
}

#[test]
fn a_type_that_can_be_null_is_found_in_other_files() {
    let project = Project::new("prefer_final_locals");
    for (name, text) in [
        (
            "lib/types.dart",
            "import 'more.dart' as m;\nexport 'more.dart' hide Hidden;\ntypedef M = int?;\ntypedef Far = m.Null_;\ntypedef Of<T> = T;\ntypedef Plain = List<int?>;\ntypedef Call = int? Function();\ntypedef MaybeCall = int Function()?;\nclass A {}\n",
        ),
        (
            "lib/more.dart",
            "part 'more_part.dart';\ntypedef Null_ = String?;\ntypedef Hidden = int;\nenum E { a }\n",
        ),
        (
            "lib/more_part.dart",
            "part of 'more.dart';\ntypedef InPart = E?;\nextension type Id(int? id) {}\n",
        ),
        (
            "lib/strange.dart",
            "import 'package:unknown/unknown.dart';\n",
        ),
    ] {
        project.write(name, text);
    }
    let own = "typedef L = K;\ntypedef K = int?;\ntypedef R = S;\ntypedef S = R;\nclass C {}\n";
    for (ty, is_fixed) in [
        ("M", false),
        ("o.M", false),
        ("Far", false),
        ("Null_", false),
        ("InPart", false),
        ("o.InPart", false),
        ("Of<int>", false),
        ("MaybeCall", false),
        ("o.Hidden", false),
        ("o.Missing", false),
        ("p.M", false),
        ("L", false),
        ("R", false),
        ("A", true),
        ("o.A", true),
        ("Id", true),
        ("E", true),
        ("Plain", true),
        ("Call", true),
        ("C", true),
        ("File", true),
        ("Widget", true),
        ("w.Widget", true),
        ("String", true),
        ("io.File", true),
        ("(int, int?)", true),
    ] {
        for (import, knows_all) in [
            ("", true),
            ("import 'package:unknown/unknown.dart';\n", false),
        ] {
            let head = format!(
                "import 'dart:io';\nimport 'dart:io' as io;\nimport 'package:flutter/widgets.dart';\nimport 'package:flutter/widgets.dart' as w;\nimport 'types.dart';\nimport 'types.dart' as o;\n{import}{own}"
            );
            let source = |keyword: &str| {
                format!("{head}void f(v) {{\n  {keyword}{ty} x = v;\n  print(x);\n}}\n")
            };
            let is_fixed = is_fixed && (knows_all || !matches!(ty, "File" | "Widget"));
            let expected = source(if is_fixed { "final " } else { "" });
            assert_eq!(project.fixed("lib/a.dart", &source("")), expected, "{ty}");
        }
    }
}

#[test]
fn types_behind_many_exports_are_found_in_time() {
    let project = Project::new("prefer_final_locals");
    let mut exports = String::new();
    for number in 0..400 {
        exports.push_str(&format!("export 'part{number}.dart';\n"));
        project.write(
            &format!("lib/part{number}.dart"),
            &format!("export 'all.dart';\nclass C{number} {{}}\ntypedef M{number} = int?;\n"),
        );
    }
    project.write("lib/all.dart", &exports);
    let (cache, libraries) = (ConfigCache::default(), Libraries::default());
    let head = "import 'all.dart';\nvoid f(dynamic v) {\n";
    for number in 0..200 {
        let line = |class: &str, keyword: &str| {
            (0..20)
                .map(|of| format!("  {keyword}{class}{of} {}{of} = v;\n", class.to_lowercase()))
                .collect::<String>()
        };
        let source = |keyword| format!("{head}{}{}}}\n", line("C", keyword), line("M", ""));
        let name = format!("lib/use{number}.dart");
        project.write(&name, &source(""));
        let path = project.0.path().join(&name);
        let settings = cache.settings(&path).unwrap();
        let fixed = fix(&source(""), &path, &settings.options, &settings, &libraries);
        assert_eq!(fixed.unwrap(), source("final "));
    }
}

#[test]
fn the_name_of_the_own_package_is_read_from_the_pubspec() {
    let source = "import 'src/one.dart';\n";
    let fixed = "import 'package:t/src/one.dart';\n";
    let from_test = "import '../lib/src/one.dart';\n";
    let outer = "lib/a.dart";
    for (pubspec, inner, name, source, expected) in [
        ("name: t\n", None, outer, source, fixed),
        ("name: t\n", None, "test/a.dart", from_test, fixed),
        ("name: t\n", None, "lib/b.dart", from_test, fixed),
        ("name: T-1\n", None, outer, source, source),
        ("version: 1.0.0\n", None, outer, source, source),
        ("name: [\n", None, outer, source, source),
        ("name: t\nworkspace: [a]\n", None, outer, source, source),
        (
            "name: t\nresolution: workspace\n",
            None,
            outer,
            source,
            source,
        ),
        (
            "name: t\n",
            Some(("example/pubspec.yaml", "name: e\n")),
            "example/a.dart",
            from_test,
            from_test,
        ),
        (
            "name: o\nworkspace: [lib]\n",
            Some(("lib/pubspec.yaml", "name: t\n")),
            outer,
            source,
            source,
        ),
        (
            "name: t\n",
            Some(("lib/src/pubspec.yaml", "name: s\n")),
            outer,
            source,
            source,
        ),
    ] {
        let rules = "always_use_package_imports, avoid_relative_lib_imports";
        let project = Project::new(rules);
        std::fs::remove_dir_all(project.0.path().join(".dart_tool")).unwrap();
        project.write("pubspec.yaml", pubspec);
        if let Some((name, text)) = inner {
            project.write(name, text);
        }
        assert_eq!(project.fixed(name, source), expected, "{pubspec} {name}");
    }
}

#[test]
fn a_file_that_needs_too_many_rounds_says_so() {
    for (rules, before, between, after) in [
        (
            "prefer_if_null_operators",
            "int? f(int? a) => ",
            "a == null ? 1 : a",
            "",
        ),
        (
            "curly_braces_in_flow_control_structures",
            "void f(List<int> a) {\n",
            "  f(a);\n",
            "}\n",
        ),
    ] {
        let is_expression = after.is_empty();
        let nested = |depth| {
            let (open, close) = if is_expression {
                ("a == null ? ", " : a")
            } else {
                ("  for (final b in a)\n", "")
            };
            let inner = [&open.repeat(depth), between, &close.repeat(depth)].concat();
            let end = if is_expression { ";\n" } else { "" };
            format!("var c = new C();\n{before}{inner}{end}{after}")
        };
        let rules = format!("{rules}, unnecessary_new");
        let result = Project::new(&rules).try_to_fix("lib/a.dart", &nested(150));
        assert!(matches!(result, Err(Error::TooManyRounds)), "{result:?}");
        assert!(!fixed(&rules, &nested(20)).contains("new"));
    }
}

#[test]
fn edits_that_touch_do_not_join_words() {
    let rules = "unnecessary_brace_in_string_interps, unnecessary_string_escapes";
    assert_eq!(
        fixed(rules, "f(a) => '${a}\\d ${a}\\-';\n"),
        "f(a) => '${a}d $a-';\n"
    );
}

#[test]
fn new_names_do_not_meet() {
    let local = "no_leading_underscores_for_local_identifiers";
    let once = fixed(
        local,
        "f() {\n  var _a = 1;\n  var __a = 2;\n  print(_a + __a);\n}\n",
    );
    assert_eq!(
        once,
        "f() {\n  var a = 1;\n  var __a = 2;\n  print(a + __a);\n}\n"
    );
    let source = "class A {\n  int? x;\n  set y(int _x) {\n    this.x = _x;\n  }\n}\n";
    assert_eq!(
        fixed(&format!("{local}, unnecessary_this"), source),
        source.replace("this.x", "x")
    );
    let nested = "f() {\n  var _a = 1;\n  g(_a, () {\n    var _a = 2;\n    return _a;\n  });\n}\n";
    assert_eq!(fixed(local, nested), nested.replace("_a", "a"));
    assert_eq!(
        fixed(local, "f(int _a) => _a;\ng(int _a) => _a;\n"),
        "f(int a) => a;\ng(int a) => a;\n"
    );
}

#[test]
fn this_stays_where_the_name_alone_is_static() {
    for source in [
        "enum E {\n  name;\n\n  String toString() => this.name.toString();\n}\n",
        "extension type E(int i) implements int {\n  static bool get isEven => true;\n  f() => this.isEven;\n}\n",
        "class A {\n  int get a => 1;\n}\n\nextension E on A {\n  static int a = 2;\n  f() => this.a;\n}\n",
    ] {
        assert_eq!(fixed("unnecessary_this", source), source);
    }
    let source = "enum E {\n  name;\n\n  int get size => 1;\n  f() => this.size;\n}\n";
    assert_eq!(
        fixed("unnecessary_this", source),
        source.replace("this.", "")
    );
}

#[test]
fn other_findings_and_files_stay() {
    let new = "f() => new A();\n";
    for (rules, name, source) in [
        ("unnecessary_this", "lib/a.dart", new),
        ("unnecessary_new", "lib/a.g.dart", new),
        ("unnecessary_new", "lib/a.pb.dart", new),
        (
            "unnecessary_new",
            "lib/a.dart",
            "f() => new A(); // ignore: unnecessary_new\n",
        ),
        (
            "unnecessary_new",
            "lib/a.dart",
            "// ignore_for_file: unnecessary_new\nf() => new A();\n",
        ),
        ("unnecessary_new", "lib/a.dart", "f() => new A()\n"),
        ("unnecessary_new", "lib/a.dart", "f() => new A('\n"),
        ("avoid_print", "lib/a.dart", "f() => print(1);\n"),
        (
            "empty_catches",
            "lib/a.dart",
            "f() {\n  try {} catch (e) {}\n}\n",
        ),
    ] {
        assert_eq!(Project::new(rules).fixed(name, source), source);
    }
}

#[test]
fn many_findings_take_time_in_proportion() {
    let nested = format!(
        "var x = {}0{};\n",
        "const [const A(".repeat(200),
        ")]".repeat(200)
    );
    let fixed_nested = fixed("unnecessary_const", &nested);
    assert_eq!(fixed_nested.matches("const").count(), 1);
    let constructors: String = (0..10_000)
        .map(|number| format!("  A.c{number}(int a) {{\n    this.a = a;\n  }}\n"))
        .collect();
    let class = |constructors: &str| format!("final class A {{\n{constructors}  int? a;\n}}\n");
    let formals = |ty: &str| {
        constructors.replace("(int a) {\n    this.a = a;\n  }", &format!("({ty}this.a);"))
    };
    let source = class(&constructors);
    assert_eq!(
        fixed("prefer_initializing_formals", &source),
        class(&formals("int "))
    );
    let numbered = |line: &str, between: &str| {
        let lines = (0..300).map(|number| line.replace('#', &number.to_string()));
        lines.collect::<Vec<_>>().join(between)
    };
    let wide = |parameter: &str, values: &str| {
        let fields = numbered("  int x#;\n", "");
        format!("class A {{\n{fields}  A({parameter}){values};\n}}\n")
    };
    let values = format!(" : {}", numbered("x# = x#", ", "));
    assert_eq!(
        fixed(
            "prefer_initializing_formals",
            &wide(&numbered("int x#", ", "), &values)
        ),
        wide(&numbered("this.x#", ", "), "")
    );
    let cases = |keyword: &str| {
        let cases: String = (0..20_000)
            .map(|number| format!("    case ({number}, {keyword}int a):\n      return a;\n"))
            .collect();
        format!("int f(Object o) {{\n  switch (o) {{\n{cases}  }}\n  return 0;\n}}\n")
    };
    assert_eq!(fixed("prefer_final_locals", &cases("")), cases("final "));
    let source = "var x = new A();\n".repeat(20_000);
    assert_eq!(
        fixed("unnecessary_new", &source),
        source.replace("new ", "")
    );
}

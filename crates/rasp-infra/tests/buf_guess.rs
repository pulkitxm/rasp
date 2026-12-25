use rasp_infra::buf::{Guess, Memory, Reason, Report, lint, lint_guessing};

type Files<'f> = &'f [(&'f str, &'f str)];

const MONEY: &str = "syntax = \"proto3\";\npackage deep;\nmessage Money { int64 cents = 1; }\n";
const USER: &str = "syntax = \"proto3\";\npackage app;\nimport \"base/money.proto\";\nmessage App { deep.Money BadName = 1; }\n";

fn guessed(files: Files<'_>, input: &str, build_adds_imports: bool) -> Report {
    let memory: Memory = files.iter().copied().collect();
    let ending_with = |import: &str| {
        let fits = |path: &&str| path.ends_with(&format!("/{import}"));
        let paths = files.iter().map(|(path, _)| *path).filter(fits);
        paths.map(str::to_owned).collect()
    };
    let guess = Guess {
        build_adds_imports: &|_| build_adds_imports,
        ending_with: &ending_with,
    };
    let report = lint_guessing(&memory, input, &guess);
    assert!(report.is_ok(), "{report:?}");
    report.unwrap_or_default()
}

fn errors(report: &Report) -> Vec<String> {
    let findings = report.findings.iter();
    findings
        .filter(|finding| finding.rule == "COMPILE")
        .map(|finding| {
            let line = finding.range.start_line;
            format!("{}:{line} {}", finding.path, finding.message)
        })
        .collect()
}

fn has_bad_name(report: &Report) -> bool {
    let mut findings = report.findings.iter();
    findings.any(|finding| finding.rule == "FIELD_LOWER_SNAKE_CASE")
}

#[test]
fn an_import_is_borrowed_from_another_folder() {
    let files: Files<'_> = &[
        ("app/src/user.proto", USER),
        ("lib/src/base/money.proto", MONEY),
    ];
    for input in ["app/src", "."] {
        let report = guessed(files, input, false);
        assert_eq!(errors(&report), Vec::<String>::new());
        assert_eq!(report.unresolved, []);
        assert!(has_bad_name(&report));
    }
    let memory: Memory = files.iter().copied().collect();
    let report = lint(&memory, "app/src").unwrap();
    assert!(
        errors(&report).contains(&"app/src/user.proto:3 imported file does not exist".to_owned())
    );
}

#[test]
fn an_import_that_is_nowhere_is_an_error_unless_the_build_adds_it() {
    let files: Files<'_> = &[("app/src/user.proto", USER)];
    let report = guessed(files, "app/src", true);
    assert_eq!(errors(&report), Vec::<String>::new());
    let [unresolved] = &report.unresolved[..] else {
        panic!("{report:?}");
    };
    assert_eq!(unresolved.path, "app/src/user.proto");
    assert_eq!(unresolved.line, 3);
    assert_eq!(unresolved.import, "base/money.proto");
    assert_eq!(unresolved.reason, Reason::Absent);
    let report = guessed(files, "app/src", false);
    assert_eq!(
        errors(&report),
        [
            "app/src/user.proto:3 imported file does not exist",
            "app/src/user.proto:4 cannot find `deep.Money` in this scope",
        ]
    );
    assert_eq!(report.unresolved, []);
}

#[test]
fn an_import_outside_the_sources_stays_an_error() {
    let files: Files<'_> = &[(
        "app/src/user.proto",
        "syntax = \"proto3\";\npackage app;\nimport \"../up.proto\";\nimport \"/abs.proto\";\nmessage App {}\n",
    )];
    assert_eq!(
        errors(&guessed(files, "app/src", true)),
        [
            "app/src/user.proto:3 import path must not refer to parent directory",
            "app/src/user.proto:4 import path must be relative",
        ]
    );
}

#[test]
fn different_files_that_fit_are_all_named() {
    let other = MONEY.replace("cents", "euros");
    let files: Files<'_> = &[
        ("app/src/user.proto", USER),
        ("one/base/money.proto", MONEY),
        ("two/base/money.proto", &other),
    ];
    let report = guessed(files, "app/src", false);
    assert_eq!(errors(&report), Vec::<String>::new());
    let reasons: Vec<&Reason> = report.unresolved.iter().map(|item| &item.reason).collect();
    let candidates = ["one/base/money.proto", "two/base/money.proto"];
    assert_eq!(
        reasons,
        [&Reason::Several(candidates.map(str::to_owned).to_vec())]
    );
}

#[test]
fn a_borrowed_file_that_needs_a_file_that_is_nowhere_is_no_error() {
    let money = "syntax = \"proto3\";\npackage deep;\nimport public \"far/away.proto\";\nmessage Money { far.Away away = 1; }\n";
    let user = USER.replace("BadName = 1;", "BadName = 1; far.Away away = 2;");
    let files: Files<'_> = &[
        ("app/src/user.proto", &user),
        ("lib/src/base/money.proto", money),
    ];
    let report = guessed(files, "app/src", false);
    assert_eq!(errors(&report), Vec::<String>::new());
    assert_eq!(report.unchecked, []);
    assert!(has_bad_name(&report));
}

#[test]
fn a_borrowed_file_that_does_not_fit_is_left_out_for_one_importer_only() {
    let bad = USER
        .replace("deep.Money", "deep.Gold")
        .replace("App", "Bad");
    let files: Files<'_> = &[
        ("app/src/bad.proto", &bad),
        ("app/src/user.proto", USER),
        ("lib/src/base/money.proto", MONEY),
    ];
    let report = guessed(files, "app/src", false);
    assert_eq!(errors(&report), Vec::<String>::new());
    let [unresolved] = &report.unresolved[..] else {
        panic!("{report:?}");
    };
    assert_eq!(unresolved.path, "app/src/bad.proto");
    assert_eq!(
        unresolved.reason,
        Reason::Misfit {
            candidate: "lib/src/base/money.proto".to_owned(),
            path: "app/src/bad.proto".to_owned(),
            line: 4,
            message: "cannot find `deep.Gold` in this scope".to_owned(),
            others: 0,
        }
    );
}

#[test]
fn copies_clash_only_where_one_file_can_see_both() {
    let apart: Files<'_> = &[("one/money.proto", MONEY), ("two/money.proto", MONEY)];
    assert_eq!(errors(&guessed(apart, ".", false)), Vec::<String>::new());
    let memory: Memory = apart.iter().copied().collect();
    assert_eq!(errors(&lint(&memory, ".").unwrap()).len(), 1);
    let user = "syntax = \"proto3\";\npackage app;\nimport \"one/money.proto\";\nimport \"mid.proto\";\nmessage App {}\n";
    let mid = "syntax = \"proto3\";\npackage mid;\nimport \"two/money.proto\";\nmessage Mid {}\n";
    let seen: Files<'_> = &[apart[0], apart[1], ("user.proto", user), ("mid.proto", mid)];
    assert_eq!(errors(&guessed(seen, ".", false)).len(), 1);
    let rooted: Files<'_> = &[
        ("src/deep/money.proto", MONEY),
        ("src/deep/again.proto", MONEY),
    ];
    assert_eq!(errors(&guessed(rooted, ".", false)).len(), 1);
}

fn rules(report: &Report, rule: &str) -> Vec<String> {
    let findings = report.findings.iter();
    findings
        .filter(|finding| finding.rule == rule)
        .map(|finding| finding.path.clone())
        .collect()
}

#[test]
fn an_import_that_is_used_does_not_hide_the_errors_of_its_file() {
    let user = USER.replace(
        "BadName = 1;",
        "BadName = 1; Nope no = 2; app.Gone gone = 3;",
    );
    let files: Files<'_> = &[
        ("app/src/user.proto", &user),
        ("lib/src/base/money.proto", MONEY),
    ];
    let report = guessed(files, "app/src", true);
    assert_eq!(
        errors(&report),
        [
            "app/src/user.proto:4 cannot find `Nope` in this scope",
            "app/src/user.proto:4 cannot find `app.Gone` in this scope",
        ]
    );
    assert_eq!(report.unresolved, []);
}

#[test]
fn every_error_of_an_import_that_does_not_fit_is_counted() {
    let user = USER.replace("deep.Money BadName = 1;", "Nope no = 2; app.Gone gone = 3;");
    let files: Files<'_> = &[
        ("app/src/user.proto", &user),
        ("lib/src/base/money.proto", MONEY),
    ];
    let report = guessed(files, "app/src", false);
    let [unresolved] = &report.unresolved[..] else {
        panic!("{report:?}");
    };
    assert!(
        matches!(&unresolved.reason, Reason::Misfit { others: 1, .. }),
        "{unresolved:?}"
    );
}

#[test]
fn a_public_import_that_is_unknown_is_named_and_can_be_what_an_import_is_for() {
    let money = "syntax = \"proto3\";\npackage deep;\nimport public \"far/away.proto\";\n";
    let user = USER.replace("deep.Money", "far.Away");
    let apart: Files<'_> = &[
        ("app/src/user.proto", &user),
        ("lib/src/base/money.proto", money),
    ];
    let beside: Files<'_> = &[
        ("app/src/user.proto", &user),
        ("app/src/base/money.proto", money),
    ];
    for (files, holder) in [
        (apart, "lib/src/base/money.proto"),
        (beside, "app/src/base/money.proto"),
    ] {
        let report = guessed(files, "app/src", true);
        assert_eq!(errors(&report), Vec::<String>::new());
        assert_eq!(rules(&report, "IMPORT_USED"), Vec::<String>::new());
        let named = report.unresolved.iter();
        let reasons: Vec<&Reason> = named
            .filter(|item| item.path == "app/src/user.proto")
            .map(|item| &item.reason)
            .collect();
        let [Reason::Behind(behind)] = &reasons[..] else {
            panic!("{reasons:?}");
        };
        assert_eq!((behind.path.as_str(), behind.line), (holder, 3));
        assert_eq!(behind.import, "far/away.proto");
        assert_eq!(behind.reason, Reason::Absent);
    }
}

#[test]
fn a_broken_file_does_not_take_other_imports_from_the_project() {
    let user = USER.replace("base/money.proto", "base/broken.proto");
    let unused = USER.replace("deep.Money", "string").replace("App", "Idle");
    let files: Files<'_> = &[
        ("app/src/bad.proto", &user),
        ("app/src/idle.proto", &unused),
        (
            "lib/src/base/broken.proto",
            "syntax = \"proto3\";\nmessage {\n",
        ),
        ("lib/src/base/money.proto", MONEY),
    ];
    let report = guessed(files, "app/src", false);
    assert_eq!(rules(&report, "IMPORT_USED"), ["app/src/idle.proto"]);
    let [unresolved] = &report.unresolved[..] else {
        panic!("{report:?}");
    };
    assert_eq!(unresolved.path, "app/src/bad.proto");
    assert!(
        matches!(&unresolved.reason, Reason::Misfit { path, .. } if path == "lib/src/base/broken.proto"),
        "{unresolved:?}"
    );
}

#[test]
fn a_borrowed_copy_does_not_make_another_file_an_error() {
    let user = "syntax = \"proto3\";\npackage app;\nimport \"money.proto\";\nimport \"base/money.proto\";\nmessage App { deep.Extra extra = 1; }\n";
    let money = format!("{MONEY}message Extra {{}}\n");
    let files: Files<'_> = &[
        ("user.proto", user),
        ("money.proto", &money),
        ("lib/base/money.proto", MONEY),
    ];
    let report = guessed(files, ".", false);
    assert_eq!(errors(&report), Vec::<String>::new());
    let [unresolved] = &report.unresolved[..] else {
        panic!("{report:?}");
    };
    assert_eq!(unresolved.path, "user.proto");
    assert_eq!(unresolved.import, "base/money.proto");
}

#[test]
fn every_group_of_files_that_clash_is_an_error() {
    let files: Files<'_> = &[
        ("one/a.proto", MONEY),
        ("one/b.proto", MONEY),
        ("two/c.proto", MONEY),
        ("two/d.proto", MONEY),
    ];
    let found = errors(&guessed(files, ".", false));
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("one/a.proto:3"), "{found:?}");
    assert!(found[1].starts_with("two/c.proto:3"), "{found:?}");
}

#[test]
fn a_number_that_two_extensions_share_is_an_error_where_they_meet() {
    let base = "syntax = \"proto2\";\npackage base;\nmessage Base { extensions 100 to 200; }\n";
    let one = "syntax = \"proto2\";\npackage one;\nimport \"base.proto\";\nextend base.Base { optional int32 one = 100; }\n";
    let two = one
        .replace("package one", "package two")
        .replace("int32 one", "int32 two");
    let user = "syntax = \"proto2\";\npackage user;\nimport \"left/one.proto\";\nimport \"right/two.proto\";\n";
    let mut files = vec![
        ("base.proto", base),
        ("left/one.proto", one),
        ("right/two.proto", &two),
    ];
    assert_eq!(errors(&guessed(&files, ".", false)), Vec::<String>::new());
    files.push(("user.proto", user));
    let found = errors(&guessed(&files, ".", false));
    assert_eq!(
        found,
        ["right/two.proto:4 field number `100` used more than once"]
    );
}

#[test]
fn many_copies_of_a_file_are_compared_in_reasonable_time() {
    let types: Vec<String> = (0..40)
        .map(|at| format!("message M{at} {{ int64 a = 1; }}\n"))
        .collect();
    let text = format!("syntax = \"proto3\";\npackage deep;\n{}", types.concat());
    let paths: Vec<String> = (0..500).map(|at| format!("copy{at}/deep.proto")).collect();
    let files: Vec<(&str, &str)> = paths
        .iter()
        .map(|path| (path.as_str(), text.as_str()))
        .collect();
    let memory: Memory = files.iter().copied().collect();
    let none = |_: &str| Vec::new();
    let guess = Guess {
        build_adds_imports: &|_| false,
        ending_with: &none,
    };
    let started = std::time::Instant::now();
    let report = lint_guessing(&memory, ".", &guess).unwrap();
    assert_eq!(errors(&report), Vec::<String>::new());
    assert!(started.elapsed().as_secs() < 15, "{:?}", started.elapsed());
}

#[test]
fn a_file_that_is_not_utf8_stays_an_error_after_a_second_attempt() {
    let user = USER.replace("deep.Money", "Nope");
    let files: [(&str, &[u8]); 3] = [
        ("app/src/user.proto", user.as_bytes()),
        ("lib/src/base/money.proto", MONEY.as_bytes()),
        (
            "app/src/latin.proto",
            b"syntax = \"proto3\";\npackage app;\n// \xf6\n",
        ),
    ];
    let memory: Memory = files.into_iter().collect();
    let guess = Guess {
        build_adds_imports: &|_| true,
        ending_with: &|_| vec!["lib/src/base/money.proto".to_owned()],
    };
    let report = lint_guessing(&memory, "app/src", &guess).unwrap();
    let found = errors(&report);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("app/src/latin.proto:3 "), "{found:?}");
    let latin = |path: &String| path == "app/src/latin.proto";
    assert!(!rules(&report, "PACKAGE_DEFINED").iter().any(latin));
    assert_eq!(report.unresolved.len(), 1, "{report:?}");
}

#[test]
fn a_borrowed_file_with_the_package_of_its_folder_fits() {
    let user = USER.replace("base/money.proto", "deep/money.proto");
    let user = user.replace("deep.Money", "deep.Mony");
    let files: Files<'_> = &[
        ("app/src/user.proto", &user),
        ("lib/src/deep/money.proto", MONEY),
    ];
    let report = guessed(files, "app/src", true);
    let expected = "app/src/user.proto:4 cannot find `deep.Mony` in this scope";
    assert_eq!(errors(&report), [expected]);
}

#[test]
fn a_circle_of_borrowed_files_is_named() {
    let part = |name: &str, next: &str| {
        format!(
            "syntax = \"proto3\";\npackage {name};\nimport \"{next}/{next}.proto\";\nmessage M {{}}\n"
        )
    };
    let (user, one, two) = (part("u", "a"), part("a", "b"), part("b", "a"));
    let user = user.replace("M {}", "M { a.M a = 1; }");
    let files: Files<'_> = &[
        ("u/u.proto", &user),
        ("one/a/a.proto", &one),
        ("two/b/b.proto", &two),
    ];
    let report = guessed(files, "u", false);
    assert!(
        report
            .unresolved
            .iter()
            .any(|item| item.path == "u/u.proto")
            || report.unchecked.iter().any(|item| item.path == "u/u.proto"),
        "{report:?}"
    );
}

#[test]
fn an_error_that_is_there_without_the_import_does_not_blame_it() {
    let user = "syntax = \"proto3\";\npackage app;\nimport \"base/money.proto\";\nmessage A { string x = 1; string y = 1; }\n";
    let files: Files<'_> = &[
        ("app/src/user.proto", user),
        ("lib/src/base/money.proto", MONEY),
    ];
    for has_build in [false, true] {
        let report = guessed(files, "app/src", has_build);
        assert_eq!(errors(&report).len(), 1, "{report:?}");
        assert_eq!(report.unresolved, []);
        assert_eq!(report.unchecked, []);
    }
}

#[test]
fn an_option_whose_type_is_unknown_behind_another_file_is_named() {
    let user = "syntax = \"proto3\";\npackage x.v1;\nimport \"x/v1/o.proto\";\noption (x.v1.opt).d.bogus = 1;\nmessage A {}\n";
    let option = "syntax = \"proto3\";\npackage x.v1;\nimport \"google/protobuf/descriptor.proto\";\nimport \"far/date.proto\";\nmessage O { far.Date d = 1; }\nextend google.protobuf.FileOptions { O opt = 50000; }\n";
    let plain =
        "syntax = \"proto3\";\npackage x.v1;\nimport \"x/v1/o.proto\";\nmessage B { O o = 1; }\n";
    let files: Files<'_> = &[
        ("x/v1/a.proto", user),
        ("x/v1/b.proto", plain),
        ("x/v1/o.proto", option),
    ];
    let report = guessed(files, ".", true);
    assert_eq!(errors(&report), Vec::<String>::new());
    let named: Vec<&str> = report
        .unresolved
        .iter()
        .map(|item| item.path.as_str())
        .collect();
    assert_eq!(named, ["x/v1/a.proto", "x/v1/o.proto"]);
    let Reason::Behind(behind) = &report.unresolved[0].reason else {
        panic!("{report:?}");
    };
    assert_eq!((behind.path.as_str(), behind.line), ("x/v1/o.proto", 4));
}

#[test]
fn an_import_of_an_unknown_public_import_is_unused_when_every_name_is_known() {
    let config = "version: v2\ndeps:\n  - buf.build/some/where\n";
    let public =
        "syntax = \"proto3\";\npackage a.v1;\nimport public \"far/date.proto\";\nmessage B {}\n";
    let plain = "syntax = \"proto3\";\npackage a.v1;\nimport \"a/v1/b.proto\";\nmessage A {}\n";
    let user = plain.replace("A {}", "A { far.Date d = 1; }");
    for (text, unused) in [(plain, 1), (user.as_str(), 0)] {
        let files: Files<'_> = &[
            ("buf.yaml", config),
            ("a/v1/a.proto", text),
            ("a/v1/b.proto", public),
        ];
        let memory: Memory = files.iter().copied().collect();
        let report = lint(&memory, ".").unwrap();
        assert_eq!(rules(&report, "IMPORT_USED").len(), unused, "{report:?}");
        let report = guessed(&files[1..], ".", true);
        assert_eq!(rules(&report, "IMPORT_USED").len(), unused, "{report:?}");
    }
}

#[test]
fn many_users_of_one_hub_are_checked_in_reasonable_time() {
    let part = |package: &str, imports: String, body: &str| {
        format!("syntax = \"proto3\";\npackage {package};\n{imports}message {body}\n")
    };
    let mut files: Vec<(String, String)> = Vec::new();
    let hub: Vec<String> = (0..1500)
        .map(|at| format!("import \"leaf/l{at}.proto\";\n"))
        .collect();
    for at in 0..1500 {
        let body = format!("L{at} {{}}");
        files.push((
            format!("app/src/leaf/l{at}.proto"),
            part("leaf", String::new(), &body),
        ));
        let imports = "import \"hub.proto\";\n".to_owned();
        let body = format!("U{at} {{}}");
        files.push((
            format!("app/src/users/u{at}.proto"),
            part("users", imports, &body),
        ));
    }
    files.push((
        "app/src/hub.proto".to_owned(),
        part("hub", hub.concat(), "H {}"),
    ));
    let wrong = part(
        "leaf",
        "import \"base/money.proto\";\n".to_owned(),
        "W { deep.Gone a = 1; }",
    );
    files.push(("app/src/leaf/l0.proto".to_owned(), wrong));
    files.push(("lib/src/base/money.proto".to_owned(), MONEY.to_owned()));
    files.push((
        "app/src/leaf/again.proto".to_owned(),
        part("leaf", String::new(), "L1 {}"),
    ));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let started = std::time::Instant::now();
    let report = guessed(&files, "app/src", false);
    assert_eq!(errors(&report).len(), 1, "{:?}", errors(&report));
    assert!(started.elapsed().as_secs() < 15, "{:?}", started.elapsed());
}

fn proto(package: &str, rest: &str) -> String {
    format!("syntax = \"proto2\";\npackage {package};\n{rest}\n")
}

fn guessed_texts(files: &[(&str, String)], input: &str, has_build: bool) -> Report {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    guessed(&files, input, has_build)
}

fn unresolved_paths(report: &Report) -> Vec<&str> {
    report
        .unresolved
        .iter()
        .map(|item| item.path.as_str())
        .collect()
}

#[test]
fn an_import_without_the_proto_ending_behind_a_borrowed_file_is_an_error() {
    let user = "import \"x/v1/p.proto\";\nmessage A { optional x.v1.P p = 1; }";
    let wrong = user.replace("p = 1;", "p = 1; optional Nope n = 2;");
    let public = "import public \"x/v1/q.protodevel\";\nmessage P {}";
    for (text, found, unchecked) in [(user, 0, 1), (&wrong, 1, 0)] {
        let files = [
            ("app/a/v1/a.proto", proto("a.v1", text)),
            ("lib/x/v1/p.proto", proto("x.v1", public)),
        ];
        for has_build in [false, true] {
            let report = guessed_texts(&files, "app", has_build);
            assert_eq!(errors(&report).len(), found, "{report:?}");
            assert_eq!(report.unchecked.len(), unchecked, "{report:?}");
        }
    }
}

#[test]
fn an_extension_of_an_unknown_message_is_named_where_an_option_uses_it() {
    for option in [
        "(o.v1.x).(u.v1.ext) = 5",
        "(o.v1.x) = { [u.v1.ext]: \"v\" }",
    ] {
        let files = [
            (
                "m/v1/m.proto",
                proto("m.v1", "message M { extensions 100 to max; }"),
            ),
            (
                "u/v1/u.proto",
                proto(
                    "u.v1",
                    "import \"dep/v1/hub.proto\";\nextend m.v1.M { optional string ext = 100; }",
                ),
            ),
            (
                "o/v1/o.proto",
                proto(
                    "o.v1",
                    "import \"m/v1/m.proto\";\nimport \"google/protobuf/descriptor.proto\";\nextend google.protobuf.MessageOptions { optional m.v1.M x = 50000; }",
                ),
            ),
            (
                "us/v1/user.proto",
                proto(
                    "us.v1",
                    &format!(
                        "import \"o/v1/o.proto\";\nimport \"u/v1/u.proto\";\nmessage U {{ option {option}; }}"
                    ),
                ),
            ),
        ];
        let report = guessed_texts(&files, ".", true);
        assert_eq!(errors(&report), Vec::<String>::new());
        assert_eq!(
            unresolved_paths(&report),
            ["u/v1/u.proto", "us/v1/user.proto"]
        );
    }
}

#[test]
fn a_borrowed_file_that_gives_nothing_beside_an_unknown_import_is_named() {
    let files = [
        (
            "app/a/v1/a.proto",
            proto(
                "a.v1",
                "import \"x/v1/p.proto\";\nimport \"q/none.proto\";\nmessage A { optional x.v1.P p = 1; optional q.Foo q = 2; }",
            ),
        ),
        ("tools/x/v1/p.proto", proto("demo.x.v1", "message Other {}")),
    ];
    let report = guessed_texts(&files, "app", true);
    assert_eq!(rules(&report, "IMPORT_USED").len(), 0, "{report:?}");
    let reasons: Vec<&Reason> = report.unresolved.iter().map(|item| &item.reason).collect();
    let untaken = Reason::Untaken("tools/x/v1/p.proto".to_owned());
    assert_eq!(reasons, [&untaken, &Reason::Absent]);
    let [(_, user), other] = files;
    let beside = [("tools/a/v1/a.proto", user), other];
    let report = guessed_texts(&beside, "tools/a", true);
    assert_eq!(rules(&report, "IMPORT_USED").len(), 1, "{report:?}");
}

#[test]
fn a_key_of_an_unknown_import_keeps_its_import_used() {
    let files = [
        (
            "a/v1/hub.proto",
            proto("a.v1", "import public \"q/none.proto\";\nmessage H {}"),
        ),
        (
            "a/v1/o.proto",
            proto(
                "a.v1",
                "import \"google/protobuf/descriptor.proto\";\nmessage M { extensions 100 to max; }\nextend google.protobuf.MessageOptions { optional M m = 50000; }",
            ),
        ),
        (
            "a/v1/u.proto",
            proto(
                "a.v1",
                "import \"a/v1/hub.proto\";\nimport \"a/v1/o.proto\";\nmessage U { option (m) = { [q.ext]: \"v\" }; }",
            ),
        ),
    ];
    let report = guessed_texts(&files, ".", true);
    assert_eq!(errors(&report), Vec::<String>::new());
    assert_eq!(rules(&report, "IMPORT_USED").len(), 0, "{report:?}");
}

#[test]
fn a_wrong_file_behind_an_import_does_not_fail_a_file_that_it_cannot_change() {
    let files = [
        (
            "s/b/v1/b.proto",
            proto(
                "b.v1",
                "import \"o/v1/o.proto\";\nmessage B { optional o.v1.K k = 1; }",
            ),
        ),
        (
            "t/o/v1/o.proto",
            proto(
                "o.v1",
                "import \"q/v1/q.proto\";\nmessage K {}\nmessage L { optional q.v1.Q q = 1; }",
            ),
        ),
        ("w/q/v1/q.proto", proto("other.v1", "message Z {}")),
    ];
    let report = guessed_texts(&files, "s", false);
    assert_eq!(errors(&report), Vec::<String>::new());
    assert_eq!(report.unresolved, []);
    assert_eq!(report.unchecked, []);
}

#[test]
fn chains_of_files_with_options_are_checked_in_reasonable_time() {
    let count = 3000;
    let mut files: Vec<(String, String)> = Vec::new();
    for at in 0..count {
        let next = format!("import \"p/f{}.proto\";\n", at + 1);
        let next = if at + 1 < count { next.as_str() } else { "" };
        let number = 50000 + at;
        let own = format!(
            "import \"google/protobuf/descriptor.proto\";\nimport \"o/o.proto\";\n{next}extend google.protobuf.MessageOptions {{ optional string e{at} = {number}; }}\nmessage M{at} {{ option (o.opt) = {{ d {{ a: 1 }} }}; }}"
        );
        files.push((format!("p/f{at}.proto"), proto("p", &own)));
    }
    let option = proto(
        "o",
        "import \"google/protobuf/descriptor.proto\";\nimport \"far/d.proto\";\nmessage O { optional far.D d = 1; }\nextend google.protobuf.MessageOptions { optional O opt = 40000; }",
    );
    files.push(("o/o.proto".to_owned(), option));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let started = std::time::Instant::now();
    let report = guessed(&files, ".", true);
    assert_eq!(report.unresolved.len(), count + 1);
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}

#[test]
fn an_extension_of_an_unknown_message_with_another_name_is_a_mismatch() {
    let config = "version: v2\ndeps:\n  - buf.build/some/where\n";
    let option = "import \"google/protobuf/descriptor.proto\";\nimport \"far/date.proto\";\nmessage Rule { optional int32 a = 1; extensions 100 to 200; }\nextend google.protobuf.MessageOptions { optional Rule rule = 50001; }\nextend far.Date { optional string e = 100; }";
    let user = "import \"a/v1/o.proto\";\nmessage A { option (rule) = {[a.v1.e]: \"v\"}; }";
    let files = [
        ("buf.yaml", config.to_owned()),
        ("a/v1/a.proto", proto("a.v1", user)),
        ("a/v1/o.proto", proto("a.v1", option)),
    ];
    let memory: Memory = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let expected = ["a/v1/a.proto:4 mismatched types"];
    assert_eq!(errors(&lint(&memory, ".").unwrap()), expected);
    assert_eq!(errors(&guessed_texts(&files[1..], ".", true)), expected);
}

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
        build_adds_imports,
        ending_with: &ending_with,
    };
    lint_guessing(&memory, input, &guess).unwrap()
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
    assert!(!errors(&report).is_empty());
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

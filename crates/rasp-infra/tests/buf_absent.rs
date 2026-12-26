use std::collections::BTreeSet;

use rasp_infra::buf::{Absent, Memory, Report, lint, lint_without};

type Files<'f> = &'f [(&'f str, &'f str)];

const DESCRIPTOR: &str = "import \"google/protobuf/descriptor.proto\";";

fn proto(package: &str, rest: &str) -> String {
    format!("syntax = \"proto2\";\npackage {package};\n{rest}\n")
}

fn without(files: Files<'_>, absent: &[(&str, &str)]) -> Result<Report, String> {
    let memory: Memory = files.iter().copied().collect();
    let mut without = Absent::new();
    for (file, import) in absent {
        let imports: &mut BTreeSet<String> = without.entry((*file).to_owned()).or_default();
        imports.insert((*import).to_owned());
    }
    lint_without(&memory, ".", &without)
}

fn found(report: &Report, rule: &str) -> Vec<String> {
    let findings = report.findings.iter();
    findings
        .filter(|finding| finding.rule == rule)
        .map(|finding| {
            let line = finding.range.start_line;
            format!("{}:{line} {}", finding.path, finding.message)
        })
        .collect()
}

#[test]
fn every_rule_runs_on_a_file_without_one_of_its_imports() {
    let text = proto(
        "a",
        "import \"far/away.proto\";\nmessage A { optional far.Away BadName = 1; optional int32 x = 1; }\nenum E { WRONG = 0; }\nservice s { rpc Do(far.Ask) returns (far.Ask); }",
    );
    let files: Files<'_> = &[("a/a.proto", &text)];
    let report = without(files, &[("a/a.proto", "far/away.proto")]).unwrap();
    assert_eq!(
        found(&report, "COMPILE"),
        ["a/a.proto:4 field number `1` used more than once"]
    );
    let text = text.replace("optional int32 x = 1;", "");
    let files: Files<'_> = &[("a/a.proto", &text)];
    let report = without(files, &[("a/a.proto", "far/away.proto")]).unwrap();
    assert_eq!(found(&report, "COMPILE"), Vec::<String>::new());
    assert_eq!(report.unchecked, []);
    for rule in [
        "FIELD_LOWER_SNAKE_CASE",
        "ENUM_VALUE_PREFIX",
        "SERVICE_PASCAL_CASE",
        "RPC_REQUEST_STANDARD_NAME",
    ] {
        assert_eq!(found(&report, rule).len(), 1, "{rule}: {report:?}");
    }
}

#[test]
fn only_the_import_of_the_named_file_is_left_open() {
    let text = |package: &str| {
        proto(
            package,
            "import \"far/away.proto\";\nmessage M { optional far.Away a = 1; }",
        )
    };
    let (one, two) = (text("one"), text("two"));
    let files: Files<'_> = &[("one/m.proto", &one), ("two/m.proto", &two)];
    let report = without(files, &[("one/m.proto", "far/away.proto")]).unwrap();
    assert_eq!(
        found(&report, "COMPILE"),
        [
            "two/m.proto:3 imported file does not exist",
            "two/m.proto:4 cannot find `far.Away` in this scope",
        ]
    );
}

#[test]
fn a_name_that_every_import_is_known_for_stays_an_error() {
    let user = proto(
        "a",
        "import \"b/b.proto\";\nmessage A { optional b.Gone gone = 1; }",
    );
    let other = proto(
        "b",
        "import \"far/away.proto\";\nmessage B { optional far.Away a = 1; }",
    );
    let files: Files<'_> = &[("a/a.proto", &user), ("b/b.proto", &other)];
    let report = without(files, &[("b/b.proto", "far/away.proto")]).unwrap();
    assert_eq!(
        found(&report, "COMPILE"),
        ["a/a.proto:4 cannot find `b.Gone` in this scope"]
    );
    let public = other.replace("import", "import public");
    let files: Files<'_> = &[("a/a.proto", &user), ("b/b.proto", &public)];
    let report = without(files, &[("b/b.proto", "far/away.proto")]).unwrap();
    assert_eq!(found(&report, "COMPILE"), Vec::<String>::new());
}

#[test]
fn an_import_is_unused_only_when_no_open_name_can_come_through_it() {
    let hub = proto("b", "import public \"far/away.proto\";\nmessage B {}");
    let user = |ty: &str| {
        proto(
            "a",
            &format!("import \"b/b.proto\";\nmessage A {{ optional {ty} x = 1; }}"),
        )
    };
    for (ty, unused) in [("int32", 1), ("far.Away", 0)] {
        let user = user(ty);
        let files: Files<'_> = &[("a/a.proto", &user), ("b/b.proto", &hub)];
        let report = without(files, &[("b/b.proto", "far/away.proto")]).unwrap();
        assert_eq!(found(&report, "IMPORT_USED").len(), unused, "{report:?}");
        let config = "version: v2\ndeps:\n  - buf.build/some/where\n";
        let files: Files<'_> = &[("buf.yaml", config), files[0], files[1]];
        let memory: Memory = files.iter().copied().collect();
        let report = lint(&memory, ".").unwrap();
        assert_eq!(found(&report, "IMPORT_USED").len(), unused, "{report:?}");
    }
}

#[test]
fn a_key_that_can_come_through_an_import_keeps_it_used() {
    let hub = proto("a", "import public \"q/none.proto\";\nmessage H {}");
    let option = proto(
        "a",
        &format!(
            "{DESCRIPTOR}\nmessage M {{ extensions 100 to max; }}\nextend google.protobuf.MessageOptions {{ optional M m = 50000; }}"
        ),
    );
    let user = proto(
        "a",
        "import \"a/hub.proto\";\nimport \"a/o.proto\";\nmessage U { option (m) = { [q.ext]: \"v\" }; }",
    );
    let files: Files<'_> = &[
        ("a/hub.proto", &hub),
        ("a/o.proto", &option),
        ("a/u.proto", &user),
    ];
    let report = without(files, &[("a/hub.proto", "q/none.proto")]).unwrap();
    assert_eq!(found(&report, "COMPILE"), Vec::<String>::new());
    assert_eq!(found(&report, "IMPORT_USED"), Vec::<String>::new());
}

#[test]
fn an_extension_of_an_open_message_fits_when_the_names_can_be_the_same() {
    let base = proto("m", "message M { extensions 100 to max; }");
    let option = proto(
        "o",
        &format!(
            "import \"m/m.proto\";\n{DESCRIPTOR}\nextend google.protobuf.MessageOptions {{ optional m.M x = 50000; }}"
        ),
    );
    for (extended, wrong) in [("m.M", 0), ("far.Date", 1)] {
        let extending = proto(
            "u",
            &format!(
                "import \"dep/hub.proto\";\nextend {extended} {{ optional string ext = 100; }}"
            ),
        );
        let user = proto(
            "us",
            "import \"o/o.proto\";\nimport \"u/u.proto\";\nmessage U { option (o.x) = { [u.ext]: \"v\" }; }",
        );
        let files: Files<'_> = &[
            ("m/m.proto", &base),
            ("o/o.proto", &option),
            ("u/u.proto", &extending),
            ("us/user.proto", &user),
        ];
        let report = without(files, &[("u/u.proto", "dep/hub.proto")]).unwrap();
        assert_eq!(found(&report, "COMPILE").len(), wrong, "{report:?}");
    }
}

#[test]
fn an_extension_number_that_a_message_set_allows_is_no_error() {
    for (number, wrong) in [
        ("600000000", 0),
        ("19500", 0),
        ("100", 0),
        ("3000000000", 1),
    ] {
        let text = proto(
            "a",
            &format!(
                "import \"far/set.proto\";\nmessage M {{}}\nextend far.Set {{ optional M m = {number}; }}"
            ),
        );
        let files: Files<'_> = &[("a/a.proto", &text)];
        let report = without(files, &[("a/a.proto", "far/set.proto")]).unwrap();
        let found = found(&report, "COMPILE");
        assert_eq!(found.len(), wrong, "{number}: {found:?}");
    }
}

#[test]
fn a_type_that_an_open_import_can_replace_or_bring_is_no_error() {
    let own = "edition = \"2024\";\npackage a.b;\nimport \"a/hidden.proto\";\nimport \"far/away.proto\";\nmessage A { Hidden h = 1; }\n";
    let hidden = "edition = \"2024\";\npackage a;\nlocal message Hidden {}\n";
    let files: Files<'_> = &[("a/b/a.proto", own), ("a/hidden.proto", hidden)];
    let report = without(files, &[("a/b/a.proto", "far/away.proto")]).unwrap();
    assert_eq!(found(&report, "COMPILE"), Vec::<String>::new());
    let own = own.replace("import \"far/away.proto\";\n", "");
    let files: Files<'_> = &[("a/b/a.proto", &own), ("a/hidden.proto", hidden)];
    assert_eq!(found(&without(files, &[]).unwrap(), "COMPILE").len(), 1);

    let plain = "edition = \"2024\";\npackage a;\nmessage Plain {}\n";
    let user = "edition = \"2024\";\npackage a;\nimport \"far/away.proto\";\nimport option \"a/plain.proto\";\nmessage A { Plain p = 1; }\n";
    let files: Files<'_> = &[("a/a.proto", user), ("a/plain.proto", plain)];
    let report = without(files, &[("a/a.proto", "far/away.proto")]).unwrap();
    assert_eq!(found(&report, "COMPILE"), Vec::<String>::new());
    let user = user.replace("import \"far/away.proto\";\n", "");
    let files: Files<'_> = &[("a/a.proto", &user), ("a/plain.proto", plain)];
    assert_eq!(found(&without(files, &[]).unwrap(), "COMPILE").len(), 1);
}

#[test]
fn an_option_whose_type_is_open_behind_another_file_is_no_error() {
    let option = proto(
        "o",
        &format!(
            "{DESCRIPTOR}\nimport \"far/date.proto\";\nmessage O {{ optional far.Date d = 1; }}\nextend google.protobuf.FileOptions {{ optional O opt = 50000; }}"
        ),
    );
    let user = proto("u", "import \"o/o.proto\";\noption (o.opt).d.any = 1;");
    let files: Files<'_> = &[("o/o.proto", &option), ("u/u.proto", &user)];
    let report = without(files, &[("o/o.proto", "far/date.proto")]).unwrap();
    assert_eq!(found(&report, "COMPILE"), Vec::<String>::new());
    let wrong = user.replace(".d.any", ".gone");
    let files: Files<'_> = &[("o/o.proto", &option), ("u/u.proto", &wrong)];
    let report = without(files, &[("o/o.proto", "far/date.proto")]).unwrap();
    assert_eq!(found(&report, "COMPILE").len(), 1, "{report:?}");
}

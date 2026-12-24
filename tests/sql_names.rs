#![cfg(feature = "sql")]

use std::path::Path;
use std::process::{Command, Output, Stdio};

const POLICIES: &[&str] = &["upper", "lower", "capitalise"];

struct File {
    dialect: &'static str,
    text: &'static str,
}

const FILES: &[File] = &[
    File {
        dialect: "clickhouse",
        text: "\
<Select> day, date, value, user, \"order\" <From> t <Where> value = 1 <And> day <In> (1, 2);
<Select> extract(<Day> <From> date), day <From> t;
<Select> DATEADD(<Day>, 1, day), DATEADD(<Month>, value, date) <From> t;
<Select> DATEADD(day, <Interval> 1 <Day>), DATEADD(day, toIntervalDay(1)), day <From> t;
<Select> sum(value) <Over> (<Partition> <By> user <Order> <By> day <Desc>), f(value, day) <From> t;
<Select> date + <Interval> 1 <Day>, day <As> value <From> t <Order> <By> day, date <Limit> 1;
<Insert> <Into> t (day, date, value, user) <Values> (1, 2, 3, 4);
<Insert> <Into> t (format, day) <Values> (1, 2);
<Insert> <Into> t (day, format) <Select> day, value <From> t;
",
    },
    File {
        dialect: "bigquery",
        text: "\
<Select> day, date, value, user, `order` <From> t <Where> value = 1 <And> day <In> (1, 2);
<Select> DATE_DIFF(day, date, <Day>), DATE_TRUNC(day, <Month>), LAST_DAY(day) <From> t;
<Select> EXTRACT(<Day> <From> day), day, STRUCT(day, value), f(date, day) <From> t;
<Select> SUM(value) <Over> (<Partition> <By> user <Order> <By> day <Desc>) <From> t;
<Select> DATE_ADD(date, <Interval> 1 <Day>), day <As> value <From> t <Order> <By> day, date;
<Insert> <Into> t (day, date, value, user) <Values> (1, 2, 3, 4);
",
    },
    File {
        dialect: "postgres",
        text: "\
<Select> day, date, value, t.user, \"order\" <From> t <Where> value = 1 <And> day <In> (1, 2);
<Select> extract(<Day> <From> date), day, f(value, day) <From> t;
<Select> sum(value) <Over> (<Partition> <By> date <Order> <By> day <Desc>) <From> t;
<Select> day <As> value <From> t <Order> <By> day, date <Limit> 1;
<Insert> <Into> t (day, date, value) <Values> (1, 2, 3);
",
    },
    File {
        dialect: "tsql",
        text: "\
<Select> <Top> 10 DATEDIFF(<Day>, day, month), month(day) <From> t;
<Select> month(day), year(month), day(day), day, month <From> t <Where> month = 1;
<Select> DATEADD(<Day>, 1, day), DATEDIFF(<Day>, day, month), DATENAME(<Month>, day) <From> t;
<Select> DATEPART(<Day>, month), DATETRUNC(<Month>, day), day <As> year <From> t;
",
    },
    File {
        dialect: "databricks",
        text: "\
<Select> date_add(day, 1), datediff(day, week), date_diff(day, week), day <From> t;
<Select> date_add(<Day>, 1, day), datediff(<Day>, day, week), dateadd(<Month>, 1, day) <From> t;
",
    },
];

fn with_keywords(text: &str, change: impl Fn(&str) -> String) -> String {
    let mut parts = text.split(['<', '>']);
    let mut written = parts.next().unwrap().to_owned();
    while let (Some(keyword), Some(rest)) = (parts.next(), parts.next()) {
        written.push_str(&change(keyword));
        written.push_str(rest);
    }
    written
}

fn in_policy(text: &str, policy: &str) -> String {
    with_keywords(text, |word| match policy {
        "upper" => word.to_uppercase(),
        "lower" => word.to_lowercase(),
        _ => word.to_owned(),
    })
}

fn in_any_case(text: &str) -> String {
    let count = std::cell::Cell::new(0);
    with_keywords(text, |word| {
        count.set(count.get() + 1);
        match count.get() % 3 {
            0 => word.to_uppercase(),
            1 => word.to_lowercase(),
            _ => word.to_owned(),
        }
    })
}

fn project(dialect: &str, policy: &str, text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("a b")).unwrap();
    let rules = "[sqruff:rules:capitalisation.keywords]\ncapitalisation_policy";
    let settings =
        format!("[sqruff]\ndialect = {dialect}\nrules = CP01,CP04,LT01,LT12\n{rules} = {policy}\n");
    std::fs::write(dir.path().join(".sqruff"), settings).unwrap();
    std::fs::write(dir.path().join("a b/q.sql"), text).unwrap();
    dir
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_CACHE_DIR", root.join(".cache"))
        .env_remove("GITHUB_ACTIONS");
    command
}

fn rasp(root: &Path, args: &[&str]) -> Output {
    let output = command(root, args).output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(!errors.contains("damage"), "{errors}");
    output
}

fn read(root: &Path) -> String {
    std::fs::read_to_string(root.join("a b/q.sql")).unwrap()
}

#[test]
fn columns_keep_their_case_beside_the_same_words_as_keywords() {
    for File { dialect, text } in FILES {
        for policy in POLICIES {
            let wanted = in_policy(text, policy);
            for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
                let dir = project(dialect, policy, &in_any_case(text));
                drop(rasp(dir.path(), args));
                assert_eq!(read(dir.path()), wanted, "{dialect} {policy} {args:?}");
                drop(rasp(dir.path(), args));
                assert_eq!(read(dir.path()), wanted, "{dialect} {policy} {args:?}");
                let check = rasp(dir.path(), &["fmt", "--check", "."]);
                assert!(check.status.success(), "{dialect} {policy}: {check:?}");
            }
        }
    }
}

#[test]
fn columns_keep_their_case_in_files_of_every_shape() {
    for File { dialect, text } in FILES {
        let (before, wanted) = (in_any_case(text), in_policy(text, "upper"));
        for shape in [
            |text: &str| text.replace('\n', "\r\n"),
            |text: &str| format!("\u{feff}{text}"),
            |text: &str| format!("-- é 日本 day\n{text}"),
            |text: &str| text.repeat(8),
        ] {
            for args in [&["fmt", "."][..], &["lint", "--fix", "."]] {
                let dir = project(dialect, "upper", &shape(&before));
                drop(rasp(dir.path(), args));
                assert_eq!(read(dir.path()), shape(&wanted), "{dialect} {args:?}");
            }
        }
        let dir = project(dialect, "upper", before.trim_end());
        drop(rasp(dir.path(), &["fmt", "."]));
        assert_eq!(read(dir.path()), wanted, "{dialect}");
    }
}

#[test]
fn a_range_changes_the_keywords_of_its_lines_and_no_name() {
    for File { dialect, text } in FILES {
        for end in ["\n", "\r\n"] {
            let written = |text: String| text.replace('\n', end);
            let before = written(in_any_case(text));
            let wanted = written(in_policy(text, "upper"));
            let dir = project(dialect, "upper", &before);
            for line in 0..text.lines().count() {
                let range = format!("{0}-{0}", line + 1);
                let mut child = command(
                    dir.path(),
                    &["fmt", "--range", &range, "--stdin-filepath", "a b/q.sql"],
                )
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
                let mut input = child.stdin.take().unwrap();
                std::io::Write::write_all(&mut input, before.as_bytes()).unwrap();
                drop(input);
                let output = child.wait_with_output().unwrap();
                let errors = String::from_utf8_lossy(&output.stderr);
                assert!(output.status.success(), "{dialect} {range}: {errors}");
                let result = String::from_utf8(output.stdout).unwrap();
                let lines = before
                    .split_inclusive('\n')
                    .zip(wanted.split_inclusive('\n'));
                let expected: String = lines
                    .enumerate()
                    .map(|(at, (old, new))| if at == line { new } else { old })
                    .collect();
                assert_eq!(result, expected, "{dialect} {range}: {errors}");
            }
        }
    }
}

#[test]
fn a_statement_too_large_to_be_read_at_once_changes_its_keywords() {
    for (dialect, start) in [
        ("tsql", "<insert> <into> t <with> (<tablock>) <values>\n"),
        ("clickhouse", "<insert> <into> t (day, value) <values>\n"),
    ] {
        let rows = "(1, 2),\n".repeat(300);
        let text = format!("{start}{rows}(3, 4);\n");
        let (before, wanted) = (in_policy(&text, "lower"), in_policy(&text, "upper"));
        let dir = project(dialect, "upper", &before);
        let settings = std::fs::read_to_string(dir.path().join(".sqruff")).unwrap();
        let settings = settings.replacen("\nrules", "\nmax_parse_nodes = 1700\nrules", 1);
        std::fs::write(dir.path().join(".sqruff"), settings).unwrap();
        for args in [
            &["fmt", "--range", "1-1", "a b/q.sql"][..],
            &["fmt", "a b/q.sql"],
        ] {
            std::fs::write(dir.path().join("a b/q.sql"), &before).unwrap();
            let output = rasp(dir.path(), args);
            assert_eq!(read(dir.path()), wanted, "{dialect} {args:?}: {output:?}");
        }
    }
}

#[test]
fn a_keyword_that_touches_a_number_changes_only_its_own_letters() {
    for (dialect, before, wanted) in [
        (
            "exasol",
            "select 1as Total from t;\n",
            "SELECT 1AS total FROM t;\n",
        ),
        (
            "postgres",
            "select $1as Day from t;\n",
            "SELECT $1AS day FROM t;\n",
        ),
    ] {
        let dir = project(dialect, "upper", before);
        let settings = std::fs::read_to_string(dir.path().join(".sqruff")).unwrap();
        let settings = settings.replace("rules = CP01,CP04,LT01,LT12", "rules = CP01,CP02")
            + "[sqruff:rules:capitalisation.identifiers]\nextended_capitalisation_policy = lower\n";
        std::fs::write(dir.path().join(".sqruff"), settings).unwrap();
        drop(rasp(dir.path(), &["lint", "--fix", "."]));
        assert_eq!(read(dir.path()), wanted, "{dialect}");
    }
}

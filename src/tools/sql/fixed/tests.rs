use std::path::Path;

use hashbrown::HashSet;
use sqruff_lib::core::config::Value;
use sqruff_lib_core::parser::segments::Tables;

use super::{Case, Rewritten, Setup, Trail, Use, line_ending};
use crate::tools::sql::config::Settings;
use crate::tools::sql::keeps_code;
use crate::tools::sql::trail::{Change, Round};

fn setup(dialect: &str, rules: &str) -> std::sync::Arc<Setup> {
    let core = [("dialect", dialect), ("rules", rules)]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), Value::String(value.into())))
        .collect();
    let settings = Settings::from([("core".to_owned(), Value::Map(core))]);
    Setup::of(settings, "", Use::Fix).unwrap()
}

fn written(dialect: &str, rules: &str, text: &str) -> String {
    match setup(dialect, rules).fix(Path::new("a.sql"), text).unwrap() {
        Rewritten::Text(fixed) => fixed,
        Rewritten::Unparsed(reason) => panic!("{text}: {reason}"),
        Rewritten::Refused(difference) => panic!("{text}: {difference}"),
    }
}

fn is_refused(dialect: &str, rules: &str, text: &str, damaged: &str) -> bool {
    let fixed = setup(dialect, rules).fix_with(Path::new("a.sql"), text, line_ending(text), |_| {
        damaged.to_owned()
    });
    matches!(fixed.unwrap(), Rewritten::Refused(_))
}

struct Tampered {
    dialect: &'static str,
    rules: &'static str,
    text: &'static str,
    fixed: &'static str,
    damaged: &'static [&'static str],
}

const TAMPERED: &[Tampered] = &[
    Tampered {
        dialect: "postgres",
        rules: "CV01",
        text: "select a <> 1 and b < 2, c != 3;\n",
        fixed: "select a <> 1 and b < 2, c <> 3;\n",
        damaged: &[
            "select a != 1 and b < 2, c <> 3;\n",
            "select a <> 1 and b > 2, c <> 3;\n",
            "select a <> 1 and b <> 2, c < 3;\n",
            "select a <> 1 and b < 2, c = 3;\n",
        ],
    },
    Tampered {
        dialect: "postgres",
        rules: "ST09",
        text: "select 1 from a left join b on b.x < a.y and a.z < b.z;\n",
        fixed: "select 1 from a left join b on a.y > b.x and a.z < b.z;\n",
        damaged: &[
            "select 1 from a left join b on b.x > a.y and a.z < b.z;\n",
            "select 1 from a left join b on a.y < b.x and a.z < b.z;\n",
            "select 1 from a left join b on a.y > b.x and b.z < a.z;\n",
            "select 1 from a left join b on a.x > b.y and a.z < b.z;\n",
        ],
    },
    Tampered {
        dialect: "postgres",
        rules: "AL01",
        text: "SELECT a FROM t b, u AS c;\n",
        fixed: "SELECT a FROM t AS b, u AS c;\n",
        damaged: &[
            "SELECT a AS FROM t b, u AS c;\n",
            "SELECT a FROM t b AS, u AS c;\n",
            "SELECT a FROM t AS b, u c;\n",
            "SELECT a FROM t AS b, u AS AS c;\n",
        ],
    },
    Tampered {
        dialect: "mysql",
        rules: "CV06",
        text: "select 1 -- c\n;\nselect 2;\n",
        fixed: "select 1; -- c\nselect 2;\n",
        damaged: &[
            "select 1 -- c\nselect 2;\n",
            "select 1;\nselect 2; -- c\n",
            "-- c\nselect 1;\nselect 2;\n",
        ],
    },
    Tampered {
        dialect: "bigquery",
        rules: "CV10",
        text: "select \"c\", 'a\\\\b';\n",
        fixed: "select \"c\", \"a\\\\b\";\n",
        damaged: &[
            "select \"c\", \"a\\b\";\n",
            "select 'c', \"a\\\\b\";\n",
            "select \"a\\\\b\", \"c\";\n",
        ],
    },
    Tampered {
        dialect: "clickhouse",
        rules: "CP01",
        text: "SELECT extract(day FROM a), day, date FROM t WHERE day = 1;\n",
        fixed: "SELECT extract(DAY FROM a), day, date FROM t WHERE day = 1;\n",
        damaged: &[
            "SELECT extract(DAY FROM a), DAY, date FROM t WHERE day = 1;\n",
            "SELECT extract(DAY FROM a), day, DATE FROM t WHERE day = 1;\n",
            "SELECT extract(DAY FROM a), day, date FROM t WHERE DAY = 1;\n",
            "SELECT extract(DAY FROM a), day, date from t WHERE day = 1;\n",
        ],
    },
    Tampered {
        dialect: "bigquery",
        rules: "CP01",
        text: "SELECT DATE_DIFF(a, b, day), day FROM t;\n",
        fixed: "SELECT DATE_DIFF(a, b, DAY), day FROM t;\n",
        damaged: &["SELECT DATE_DIFF(a, b, DAY), DAY FROM t;\n"],
    },
    Tampered {
        dialect: "postgres",
        rules: "CP01,CP02",
        text: "SELECT value, Name FROM t WHERE a is NULL;\n",
        fixed: "SELECT value, name FROM t WHERE a IS NULL;\n",
        damaged: &["SELECT VALUE, name FROM t WHERE a IS NULL;\n"],
    },
];

#[test]
fn a_change_is_allowed_only_at_the_place_of_its_fix() {
    for case in TAMPERED {
        let Tampered {
            dialect,
            rules,
            text,
            fixed,
            damaged,
        } = case;
        assert_eq!(written(dialect, rules, text), *fixed);
        for damaged in *damaged {
            assert!(is_refused(dialect, rules, text, damaged), "{damaged}");
        }
    }
}

#[test]
fn a_fix_that_noqa_turns_off_is_no_excuse() {
    let text = "SELECT a FROM t b; -- noqa: AL01\nSELECT a FROM t b;\n";
    let fixed = "SELECT a FROM t b; -- noqa: AL01\nSELECT a FROM t AS b;\n";
    assert_eq!(written("postgres", "AL01", text), fixed);
    let damaged = "SELECT a FROM t AS b; -- noqa: AL01\nSELECT a FROM t AS b;\n";
    assert!(is_refused("postgres", "AL01", text, damaged));
}

#[test]
fn line_ends_inside_strings_are_kept_beside_a_fix() {
    let text = "SELECT 'a\r\nb' FROM t b;\r\n";
    let fixed = "SELECT 'a\r\nb' FROM t AS b;\r\n";
    assert_eq!(written("postgres", "AL01", text), fixed);
    let damaged = "SELECT 'a\nb' FROM t AS b;\r\n";
    assert!(is_refused("postgres", "AL01", text, damaged));
}

#[test]
fn only_a_word_that_the_tree_marks_as_a_keyword_changes_its_case() {
    let setup = setup("clickhouse", "CP01");
    let follow = |word: &str, after: &str| {
        let text = "SELECT day FROM t";
        let read = |tables: &Tables, text: &str| {
            let parsed = setup.parse(tables, Path::new("a.sql"), text).unwrap();
            parsed.tree.unwrap()
        };
        let tables = Tables::default();
        let (root, after) = (read(&tables, text), read(&tables, after));
        let tokens = root.get_raw_segments();
        let token = tokens.iter().find(|token| token.raw() == word).unwrap();
        let dialect = setup.config.get_dialect();
        let mut trail = Trail::new(text, dialect, Case::Keywords, false);
        let round = Round {
            code: "CP01",
            root: &root,
            change: Change::Case(HashSet::from_iter([token.id()])),
        };
        trail.follow(round, &after);
        trail.finish(after.raw())
    };
    assert!(follow("FROM", "SELECT day from t").is_ok());
    assert!(follow("day", "SELECT DAY FROM t").is_err());
    assert!(follow("FROM", "SELECT DAY FROM t").is_err());
}

#[test]
fn a_range_keeps_the_names_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(".sqruff"),
        "[sqruff]\ndialect = clickhouse\n",
    )
    .unwrap();
    let path = dir.path().join("a.sql");
    let keeps = |before: &str, after: &str| {
        let ends = ["\n", "\r\n"].map(|end| {
            let [before, after] = [before, after].map(|text| text.replace('\n', end));
            let mark = "\u{feff}";
            assert_eq!(
                keeps_code(&path, &before, &after).unwrap(),
                keeps_code(&path, &[mark, &before].concat(), &[mark, &after].concat()).unwrap()
            );
            keeps_code(&path, &before, &after).unwrap()
        });
        assert_eq!(ends[0], ends[1]);
        ends[0]
    };
    let text = "select a from t;\nselect extract(day from b), day from t where value is null;\n";
    let good = "select a from t;\nSELECT extract(DAY FROM b), day FROM t WHERE value IS NULL;\n";
    assert!(keeps(text, text));
    assert!(keeps(text, good));
    for (name, wrong) in [("), day", "), DAY"), ("value", "VALUE"), (" a ", " A ")] {
        assert!(!keeps(text, &good.replace(name, wrong)), "{wrong}");
        assert!(!keeps(text, &text.replace(name, wrong)), "{wrong}");
    }
    let unread = "select a from t;\nselect from from from;\n";
    assert!(!keeps(
        unread,
        &unread.replace("select from", "SELECT from")
    ));
}

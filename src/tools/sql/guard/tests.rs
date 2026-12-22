use std::sync::{Arc, Mutex};

use sqruff_lib::core::config::FluffConfig;
use sqruff_lib_core::dialects::init::DialectKind;

use super::{Allowed, Case, Changes, compare};

fn config(dialect: DialectKind) -> Arc<FluffConfig> {
    static KNOWN: Mutex<Vec<(DialectKind, Arc<FluffConfig>)>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap();
    if let Some((_, config)) = known.iter().find(|(name, _)| *name == dialect) {
        return Arc::clone(config);
    }
    let config = Arc::new(FluffConfig::from_kwargs(Some(dialect), None, None));
    known.push((dialect, Arc::clone(&config)));
    config
}

fn check(dialect: DialectKind, before: &str, after: &str) -> Result<(), String> {
    check_with(dialect, before, after, Changes::default())
}

fn check_with(
    dialect: DialectKind,
    before: &str,
    after: &str,
    changes: Changes,
) -> Result<(), String> {
    let config = config(dialect);
    let allowed = Allowed {
        dialect: config.get_dialect(),
        case: Case::Keywords,
        comments_leave_statements: false,
        placeholders: false,
        changes,
    };
    compare(before, after, &allowed).map_err(|difference| difference.to_string())
}

const SAME: &[(DialectKind, &str, &str)] = &[
    (
        DialectKind::Ansi,
        "SELECT 'it\\'s' AS a,  'b\\'s' AS b",
        "SELECT 'it\\'s' AS a, 'b\\'s' AS b",
    ),
    (DialectKind::Mysql, "select N'x'", "select n'x'"),
    (
        DialectKind::Clickhouse,
        "select a from t where b in (1)",
        "SELECT a FROM t WHERE b IN (1)",
    ),
    (
        DialectKind::Bigquery,
        "select a-b from t",
        "select a - b from t",
    ),
    (
        DialectKind::Ansi,
        "select a,b from t",
        "SELECT\n    a, b\nFROM t\n",
    ),
    (
        DialectKind::Ansi,
        "select a -- c\n, b",
        "select -- c\n a, b",
    ),
    (
        DialectKind::Ansi,
        "select 'it\\'s'  , b",
        "select 'it\\'s', b",
    ),
    (DialectKind::Ansi, "select 'c:\\'  , b", "select 'c:\\', b"),
    (DialectKind::Ansi, "select a=-1", "select a = -1"),
    (DialectKind::Postgres, "select a=-1", "select a = -1"),
    (
        DialectKind::Postgres,
        "select $$a  b$$  ,c",
        "select $$a  b$$, c",
    ),
    (
        DialectKind::Hive,
        "a array<array<int>>",
        "a array<\n array<int>\n>",
    ),
    (DialectKind::Hive, "SET a.b = x-y ;", "SET a.b=x-y;"),
    (DialectKind::Tsql, "select 1\nGO\n", "select 1\ngo\n"),
    (
        DialectKind::Snowflake,
        "select seq.nextval",
        "select seq.NEXTVAL",
    ),
    (DialectKind::Mysql, "select count (*)", "select count(*)"),
    (
        DialectKind::Ansi,
        "/* a\n   b */ select 1",
        "/* a\nb */\nselect 1",
    ),
    (
        DialectKind::Ansi,
        "select 1\r\n-- c\r\n",
        "select 1\n-- c\n",
    ),
];

const HINTS: &[(DialectKind, &str, &str)] = &[(
    DialectKind::Sparksql,
    "select /*+ a(1,b c) */ d",
    "select /*+ a(1, b c) */ d",
)];

const DIFFERENT: &[(DialectKind, &str, &str)] = &[
    (
        DialectKind::Ansi,
        "select 'C:\\', 'as  x, ' from t -- it's",
        "select 'C:\\', ' as x, ' from t -- it' s",
    ),
    (
        DialectKind::Athena,
        "select 'C:\\', 'as  x, ' from t -- it's",
        "select 'C:\\', ' as x, ' from t -- it' s",
    ),
    (
        DialectKind::Databricks,
        "select r'C:\\', 'as  x, ' from t -- it's",
        "select r'C:\\', ' as x, ' from t -- it' s",
    ),
    (
        DialectKind::Clickhouse,
        "select a order by tuple()",
        "select a order by TUPLE()",
    ),
    (
        DialectKind::Clickhouse,
        "create table t (a String)",
        "create table t (a STRING)",
    ),
    (
        DialectKind::Clickhouse,
        "insert into t format CSV\n1,2",
        "insert into t format CSV\n1, 2",
    ),
    (DialectKind::Postgres, "select E'a'\n'b'", "select E'a' 'b'"),
    (
        DialectKind::Postgres,
        "\\copy t from stdin\n1  2\n\\.\n",
        "\\copy t from stdin\n1 2\n\\.\n",
    ),
    (
        DialectKind::Tsql,
        "select 1\nGO -- c\nselect 2",
        "select 1 GO -- c\nselect 2",
    ),
    (
        DialectKind::Oracle,
        "exec foo(1)\nselect 1;",
        "exec foo(1) select 1;",
    ),
    (
        DialectKind::Sqlite,
        ".mode csv\nselect 1;",
        ".mode csv select 1;",
    ),
    (
        DialectKind::Snowflake,
        "!set x=true\nselect 1;",
        "!set x=true select 1;",
    ),
    (
        DialectKind::Hive,
        "ADD JAR /tmp/my-lib.jar;",
        "ADD JAR /tmp/my - lib.jar;",
    ),
    (
        DialectKind::Bigquery,
        "select a from my-proj.d.t",
        "select a from my - proj.d.t",
    ),
    (
        DialectKind::Mysql,
        "create table count (a int)",
        "create table count(a int)",
    ),
    (DialectKind::Ansi, "{%- if x -%}", "{% - if x -%}"),
    (
        DialectKind::Doris,
        "select a --b\nfrom t",
        "select a - -b\nfrom t",
    ),
    (
        DialectKind::Ansi,
        "select -- c\n a\nfrom t",
        "select -- c a\nfrom t",
    ),
    (DialectKind::Ansi, "select a", "select A"),
    (DialectKind::Ansi, "select t.date", "select t.DATE"),
    (DialectKind::Ansi, "select 'a  b'", "select 'a b'"),
    (DialectKind::Ansi, "select 'a\r\nb'", "select 'a\nb'"),
    (
        DialectKind::Ansi,
        "select 1; -- c\nselect 2;",
        "-- c\nselect 1;\nselect 2;",
    ),
    (DialectKind::Ansi, "select a /* c */", "select a"),
    (DialectKind::Ansi, "select a", "select a -- c"),
    (DialectKind::Ansi, "select a <= b", "select a < = b"),
    (DialectKind::Ansi, "select 1", "select 1 1"),
    (
        DialectKind::Postgres,
        "select a operator(p.<%) b",
        "select a operator(p.< %) b",
    ),
    (
        DialectKind::Postgres,
        "create operator <~>",
        "create operator < ~>",
    ),
    (DialectKind::Postgres, "select 'a'\n'b'", "select 'a' 'b'"),
    (DialectKind::Postgres, "select e'a'", "select e 'a'"),
    (
        DialectKind::Postgres,
        "\\echo a  b\nselect 1",
        "\\echo a b\nselect 1",
    ),
    (
        DialectKind::Postgres,
        "COPY t FROM stdin;\na  b\n\\.\nselect 1;",
        "COPY t FROM stdin;\na b\n\\.\nselect 1;",
    ),
    (DialectKind::Hive, "SET a.b=x-y;", "SET a.b=x - y;"),
    (DialectKind::Impala, "SET a=x-y;", "SET a=x - y;"),
    (
        DialectKind::Tsql,
        "select 1\nGO\nselect 2",
        "select 1 GO\nselect 2",
    ),
    (DialectKind::Tsql, "select [a  b]", "select [a b]"),
    (
        DialectKind::Oracle,
        "PROMPT it's  here\nselect 1;",
        "PROMPT it's here\nselect 1;",
    ),
    (
        DialectKind::Oracle,
        "SET ECHO ON\nSET VERIFY OFF\n",
        "SET ECHO ON SET VERIFY OFF\n",
    ),
    (
        DialectKind::Oracle,
        "begin null; end;\n/\nselect 1;",
        "begin null; end; /\nselect 1;",
    ),
    (
        DialectKind::Oracle,
        "select q'[it's  a]' from t",
        "select q'[it's a]' from t",
    ),
    (DialectKind::Mysql, "select count(*)", "select count (*)"),
    (
        DialectKind::Mysql,
        "create user 'a'@'b'",
        "create user 'a' @'b'",
    ),
    (
        DialectKind::Mysql,
        "/*!40101 SET a=1 */;",
        "/*!40101  SET a=1 */;",
    ),
    (
        DialectKind::Mysql,
        "DELIMITER ;\nselect 1",
        "DELIMITER;\nselect 1",
    ),
    (DialectKind::Mysql, "select 1 # c\n, 2", "select 1 # c, 2"),
    (
        DialectKind::Snowflake,
        "select 1 // c\n, 2",
        "select 1 // c, 2",
    ),
    (
        DialectKind::Bigquery,
        "select '''a  'b'''",
        "select '''a 'b'''",
    ),
];

#[test]
fn a_change_of_layout_is_no_difference() {
    for (dialect, before, after) in SAME.iter().chain(HINTS) {
        assert_eq!(check(*dialect, before, after), Ok(()), "{before}");
        assert_eq!(check(*dialect, before, before), Ok(()), "{before}");
    }
}

#[test]
fn a_change_of_the_code_is_a_difference() {
    for (dialect, before, after) in DIFFERENT {
        assert!(check(*dialect, before, after).is_err(), "{before}");
        assert_eq!(check(*dialect, before, before), Ok(()), "{before}");
    }
}

#[test]
fn a_difference_names_its_line() {
    assert_eq!(
        check(
            DialectKind::Ansi,
            "select 1;\nselect a",
            "select 1;\nselect b"
        ),
        Err("line 2: `a` would become `b`".to_owned())
    );
    assert_eq!(
        check(
            DialectKind::Ansi,
            "select 1;\n\nselect a",
            "select 1;\n\nselect"
        ),
        Err("line 3: `a` would be lost".to_owned())
    );
}

#[test]
fn a_rule_may_change_what_it_recorded_and_nothing_else() {
    let mut changes = Changes::default();
    changes.add(DialectKind::Ansi, "AS");
    let before = "select a b from t c";
    let check = |after| check_with(DialectKind::Ansi, before, after, changes.clone());
    assert_eq!(check("select a as b from t c"), Ok(()));
    assert_eq!(check(before), Ok(()));
    assert!(check("select a as b from t as c").is_err());
    assert!(check("select a as from t c").is_err());
}

#[test]
fn a_recorded_change_does_not_free_the_same_word_elsewhere() {
    let mut changes = Changes::default();
    changes.remove(DialectKind::Ansi, "a");
    let check = |before, after| check_with(DialectKind::Ansi, before, after, changes.clone());
    assert_eq!(check("select b, c from t a", "select b, c from t"), Ok(()));
    assert!(check("select a, b from t a", "select b, a from t").is_err());
    assert!(check("select a - b, a from t", "select b - a, a from t").is_err());
}

#[test]
fn a_string_does_not_become_a_name() {
    let mut changes = Changes::default();
    changes.remove(DialectKind::Clickhouse, "'Hello'");
    changes.add(DialectKind::Clickhouse, "hello");
    changes.add(DialectKind::Clickhouse, "\"Hello\"");
    let check = |after| {
        check_with(
            DialectKind::Clickhouse,
            "select 'Hello'",
            after,
            changes.clone(),
        )
    };
    assert!(check("select hello").is_err());
    assert_eq!(check("select \"Hello\""), Ok(()));
}

#[test]
fn long_lines_are_compared_in_linear_time() {
    let texts = [
        (DialectKind::Ansi, "(1, 'a'), ".repeat(100_000)),
        (DialectKind::Tsql, "[a ".repeat(100_000)),
        (DialectKind::Ansi, "{{ ${ $( ".repeat(50_000)),
        (DialectKind::Postgres, "+".repeat(300_000)),
        (DialectKind::Postgres, "COPY t FROM stdin;\n".repeat(30_000)),
        (
            DialectKind::Exasol,
            format!("CREATE SCRIPT s AS\n{}", "\n".repeat(300_000)),
        ),
    ];
    for (dialect, text) in texts {
        let started = std::time::Instant::now();
        assert_eq!(check(dialect, &text, &text), Ok(()));
        assert!(started.elapsed().as_secs() < 20, "{dialect:?}");
    }
}

#[test]
fn text_of_any_kind_equals_itself() {
    let pieces = [
        "'", "\"", "`", "$$", "/*", "*/", "--", "#", "\n", "\r\n", "\\", "[", "]", "{{", "}}", ";",
        "é", "SET ", "=", "COPY ", "FROM ", "stdin", "q'[", "1.", ".5", "@", ":", "%(", "GO", "<",
        ">", "\u{feff}", "array", " ",
    ];
    let mut seed = 1_u64;
    for _ in 0..400 {
        let mut text = String::new();
        for _ in 0..24 {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963);
            let place = usize::try_from(seed >> 40).unwrap() % pieces.len();
            text.push_str(pieces[place]);
        }
        for dialect in [
            DialectKind::Ansi,
            DialectKind::Postgres,
            DialectKind::Mysql,
            DialectKind::Oracle,
            DialectKind::Tsql,
            DialectKind::Bigquery,
            DialectKind::Snowflake,
            DialectKind::Hive,
            DialectKind::Exasol,
        ] {
            assert_eq!(check(dialect, &text, &text), Ok(()), "{text:?}");
        }
    }
}

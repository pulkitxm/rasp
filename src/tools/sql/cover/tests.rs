use sqruff_lib_core::dialects::init::DialectKind;

use super::{covers, is_name_of_a_hole, lost_command, with_name, with_one_last_line_end};

fn shown(dialect: DialectKind, text: &str) -> String {
    let mut shown = text.to_owned();
    if let Some(covers) = covers(text, dialect) {
        for cover in covers.spans.values().rev() {
            shown.replace_range(cover.source.clone(), &cover.shown);
        }
    }
    shown
}

#[test]
fn stand_ins_are_as_wide_as_the_text() {
    for (dialect, text, expected) in [
        (DialectKind::Postgres, "a {{ b }}", "a _0_____"),
        (DialectKind::Ansi, "a {{ b }}", "a \"00000\""),
        (DialectKind::Mysql, "a {{ b }}, %s", "a `00000`, `1`"),
        (DialectKind::Postgres, "a {% if %} b", "a /*    */ b"),
        (
            DialectKind::Postgres,
            "drop table :a, :\"b\"; copy c from :'d';",
            "drop table _0, _1__; copy c from '02';",
        ),
        (
            DialectKind::Postgres,
            "create function a() returns b as :LIB, 'c' language c; select d as :LIB;",
            "create function a() returns b as '00', 'c' language c; select d as _0__;",
        ),
        (
            DialectKind::Postgres,
            "create table a as :QUERY; create tablespace b location :PATH;",
            "create table a as select 1; create tablespace b location '000';",
        ),
        (DialectKind::Postgres, ":RUN select 1;", "/**/ select 1;"),
        (DialectKind::Postgres, "select @a@.b(c)", "select _0_.b(c)"),
        (
            DialectKind::Postgres,
            "select a=@b@.c()",
            "select a=_0_.c()",
        ),
        (DialectKind::Sparksql, "set a.b = ${c};", "/*           */"),
    ] {
        assert_eq!(shown(dialect, text), expected);
    }
}

#[test]
fn a_command_ends_the_statement_that_it_sends() {
    for (dialect, text, expected) in [
        (
            DialectKind::Oracle,
            "select 1\n/\n/\n",
            "select 1\n;--\n--\n",
        ),
        (DialectKind::Ansi, "select 1\ngo\n", "select 1\n;--\n"),
        (DialectKind::Mysql, "select 1\\G\n", "select 1;--\n"),
        (
            DialectKind::Ansi,
            "\\echo a\nselect 1;\n",
            "--\nselect 1;\n",
        ),
        (
            DialectKind::Mysql,
            "delimiter $$\nselect '$$' $$\n$$\ndelimiter ;\nselect $$\n",
            "--\nselect '$$' ;\n/**/\n--\nselect $$\n",
        ),
    ] {
        assert_eq!(shown(dialect, text), expected);
    }
}

#[test]
fn text_without_a_reason_for_it_has_no_stand_in() {
    for (dialect, text) in [
        (DialectKind::Ansi, ""),
        (DialectKind::Ansi, "select '{{ a }}', \"${b}\" -- {% c %}\n"),
        (DialectKind::Tsql, "select 1\nGO\n"),
        (DialectKind::Oracle, "start with a = 1\n"),
        (DialectKind::Sqlite, ".where a = 1\n"),
        (DialectKind::Postgres, "\\where a = 1\n"),
        (DialectKind::Postgres, "drop table a if exists;"),
        (DialectKind::Postgres, "select a::int, a[1:2], b := 1;"),
        (DialectKind::Tsql, "create index a on b (c) where ((d;"),
    ] {
        assert!(covers(text, dialect).is_none(), "{text}");
    }
}

#[test]
fn only_a_whole_name_of_a_stand_in_is_put_back() {
    let message = with_name("\"my_0\" _01 \"_0\" and _0", "_0", "%s");
    assert_eq!(message, "\"my_0\" _01 \"%s\" and %s");
    assert!(is_name_of_a_hole("_0") && is_name_of_a_hole("_12___"));
    assert!(!is_name_of_a_hole("_") && !is_name_of_a_hole("_0a") && !is_name_of_a_hole("a0"));
}

#[test]
fn a_command_that_leaves_its_line_is_lost() {
    let lost = |before: &str, after: &str| lost_command(before, after, DialectKind::Postgres);
    let text = "select 1;\n  \\echo a\n";
    assert_eq!(lost(text, text), None);
    let command = Some("\\echo a".to_owned());
    assert_eq!(lost(text, "select 1;\n\\echo a\n"), command);
    assert_eq!(lost(text, "select 1; \\echo a\n"), command);
    assert_eq!(lost(text, "select 1;\n"), command);
}

#[test]
fn a_text_ends_in_one_line_end() {
    let end = |text: &str| with_one_last_line_end(text, DialectKind::Postgres, "\n");
    assert_eq!(end("select 1;\n"), None);
    assert_eq!(end("select 1;").as_deref(), Some("select 1;\n"));
    assert_eq!(end("select 1;\n \n\n").as_deref(), Some("select 1;\n"));
    assert_eq!(end("copy a from stdin;\nb\n\n\\.\n"), None);
    assert_eq!(end(""), None);
}

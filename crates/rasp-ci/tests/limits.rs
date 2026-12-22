#![expect(clippy::unwrap_used, reason = "a failing test may panic")]

use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use rasp_ci::Finding;
use rasp_ci::actions::lint;
use rasp_ci::shell::NoShellLinter;

const STACK: usize = 1024 * 1024;

fn findings(source: &str) -> Vec<Finding> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, || {
                lint(
                    source.as_bytes(),
                    Path::new("ci.yml"),
                    "ci.yml",
                    None,
                    &NoShellLinter,
                )
                .unwrap()
            })
            .unwrap()
            .join()
            .unwrap()
    })
}

fn messages(source: &str) -> Vec<String> {
    findings(source)
        .into_iter()
        .map(|finding| finding.message)
        .collect()
}

fn matrix(rows: &str) -> String {
    format!(
        "on: push\njobs:\n  a:\n    strategy:\n      matrix:\n{rows}    runs-on: ubuntu-latest\n    steps:\n      - run: make\n"
    )
}

fn condition(expression: &str) -> String {
    format!(
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: make\n        if: {expression}\n"
    )
}

fn within(limit: Duration, source: &str) -> Vec<String> {
    let started = Instant::now();
    let found = messages(source);
    let taken = started.elapsed();
    assert!(taken < limit, "took {taken:?}");
    found
}

#[test]
fn a_chain_of_anchors_counts_as_nesting() {
    let mut chain = String::from("x:\n  - &a0 [1]\n");
    for level in 1..=50_000 {
        writeln!(chain, "  - &a{level} [*a{}]", level - 1).unwrap();
    }
    let found = messages(&format!(
        "{chain}{}",
        matrix("        v: [*a50000]\n        exclude: [{v: *a50000}]\n")
    ));
    assert!(
        found
            .iter()
            .any(|message| message.contains("nested more than")),
        "{found:?}"
    );
}

#[test]
fn a_chain_of_anchors_below_the_limit_is_checked() {
    let mut chain = String::from("x:\n  - &a0 [1]\n");
    for level in 1..=150 {
        writeln!(chain, "  - &a{level} [*a{}]", level - 1).unwrap();
    }
    let found = messages(&format!(
        "{chain}{}",
        matrix("        v: [*a150, *a150]\n        exclude: [{v: *a149}]\n")
    ));
    for expected in ["duplicate value [[", "does not match in matrix"] {
        assert!(
            found.iter().any(|message| message.contains(expected)),
            "{expected}"
        );
    }
}

#[test]
fn chains_of_accesses_inside_parentheses_count_as_nesting() {
    let expression = format!(
        "{}github{}",
        "(".repeat(90),
        format!("{})", ".event".repeat(900)).repeat(90)
    );
    let found = messages(&condition(&expression));
    assert!(
        found
            .iter()
            .any(|message| message == "expression is nested too deeply"),
        "{found:?}"
    );
}

#[test]
fn expressions_just_below_the_limits_are_checked() {
    for expression in [
        format!("{}github.ref{}", "(".repeat(98), ")".repeat(98)),
        format!("github.event{}", ".a".repeat(490)),
        format!("github.event{}", "[github.ref]".repeat(490)),
        format!("{}github.ref", "!".repeat(98)),
        format!("{}github.event{}", "(".repeat(98), ".a.a.a.a)".repeat(98)),
        vec!["github.ref"; 98].join(" == "),
        format!(
            "{}github.ref{}",
            "contains(".repeat(98),
            ", 'a')".repeat(98)
        ),
    ] {
        let source = condition("true").replace("make", &format!("echo ${{{{ {expression} }}}}"));
        let found = messages(&source);
        assert!(
            !found.iter().any(|message| message.contains("nested")),
            "{found:?}"
        );
    }
}

#[test]
fn a_flat_condition_is_not_nested() {
    for terms in [200, 5_000] {
        for operator in ["||", "&&"] {
            let expression = vec!["github.ref == 'a'"; terms].join(&format!(" {operator} "));
            assert_eq!(messages(&condition(&expression)), Vec::<String>::new());
        }
        let mixed = vec!["github.ref == 'a' && github.actor"; terms].join(" || ");
        assert_eq!(
            messages(&condition(&format!("${{{{ ({mixed}) != 'b' }}}}"))),
            Vec::<String>::new()
        );
    }
}

#[test]
fn a_list_shared_by_many_rows_is_not_copied() {
    let list: Vec<String> = (0..50_000).map(|n| n.to_string()).collect();
    let mut rows = format!("        r0: &list [{}]\n", list.join(","));
    for row in 1..10_000 {
        writeln!(rows, "        r{row}: *list").unwrap();
    }
    let found = within(Duration::from_secs(20), &matrix(&rows));
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_long_row_is_checked_in_linear_time() {
    let values: Vec<String> = (0..60_000).map(|n| format!("v{n}")).collect();
    let list = values.join(",");
    let excluded: Vec<String> = values
        .iter()
        .map(|value| format!("{{v: {value}}}"))
        .collect();
    let rows = format!(
        "        v: [{list},v7]\n        exclude: [{}]\n",
        excluded.join(",")
    );
    let found = within(Duration::from_secs(20), &matrix(&rows));
    assert_eq!(found.len(), 1);
    assert!(
        found
            .iter()
            .all(|m| m.starts_with("duplicate value \"v7\""))
    );
}

#[test]
fn a_long_text_used_many_times_is_not_copied() {
    let mut env = format!("env:\n  A: &text \"{}\"\n", "x".repeat(500_000));
    for name in 0..30_000 {
        writeln!(env, "  V{name}: *text").unwrap();
    }
    let found = within(
        Duration::from_secs(20),
        &format!("{env}{}", condition("true || github.ref")),
    );
    assert!(
        found.len() <= 1 && found.iter().all(|m| m.contains("too large")),
        "{found:?}"
    );
}

#![expect(clippy::unwrap_used, reason = "a failing test may panic")]

use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use rasp_ci::Checked;
use rasp_ci::actions::lint;
use rasp_ci::shell::NoShellLinter;

const STACK: usize = 2 * 1024 * 1024;

fn findings(source: &str) -> Checked {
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
    let checked = findings(source);
    let unchecked = checked.unchecked.iter().map(ToString::to_string);
    checked
        .findings
        .into_iter()
        .map(|finding| finding.message)
        .chain(unchecked)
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

fn names(count: usize) -> String {
    let names: Vec<String> = (0..count).map(|index| format!("n{index}")).collect();
    names.join(", ")
}

fn assert_complete(found: &[String]) {
    assert!(
        !found.iter().any(|message| message.contains("too large")),
        "the check is incomplete"
    );
}

#[test]
fn steps_shared_by_many_jobs_are_checked_completely() {
    let step = format!(
        "      - run: |\n{}",
        "          echo some text\n".repeat(12)
    );
    let mut source = format!(
        "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps: &s\n{}",
        step.repeat(60)
    );
    for index in 0..255 {
        write!(
            source,
            "  j{index}:\n    runs-on: ubuntu-latest\n    steps: *s\n"
        )
        .unwrap();
    }
    assert_eq!(messages(&source), Vec::<String>::new());
}

#[test]
fn a_wrong_output_used_many_times_is_reported_every_time() {
    let mut source = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    outputs:\n".to_owned();
    for index in 0..150 {
        writeln!(source, "      o{index}: a").unwrap();
    }
    source.push_str(
        "    steps:\n      - run: make\n  b:\n    needs: a\n    runs-on: ubuntu-latest\n    env:\n",
    );
    for index in 0..2_000 {
        writeln!(source, "      A{index}: ${{{{ needs.a.outputs.wrong }}}}").unwrap();
    }
    source.push_str("    steps:\n      - run: make\n");
    assert_eq!(findings(&source).findings.len(), 2_000);
}

#[test]
fn long_lists_on_one_line_are_checked_in_linear_time() {
    let limit = Duration::from_secs(20);
    let steps = "    steps:\n      - run: make\n";
    let job = format!("jobs:\n  a:\n    runs-on: ubuntu-latest\n{steps}");
    let list = names(20_000);
    let found = within(limit, &format!("on: [{list}]\n{job}"));
    assert_eq!(found.len(), 20_000);
    let found = within(
        limit,
        &format!("on: push\njobs:\n  a:\n    needs: [{list}]\n    runs-on: ubuntu-latest\n{steps}"),
    );
    assert_eq!(found.len(), 20_000);
    let row = format!("        v: [{}]\n", vec!["1"; 20_000].join(","));
    let found = within(limit, &matrix(&row));
    assert_eq!(found.len(), 19_999);
    assert_complete(&found);
}

#[test]
fn json_with_many_different_objects_is_typed_in_linear_time() {
    let objects: Vec<String> = (0..10_000)
        .map(|index| format!("{{\"a{index}\":1}}"))
        .collect();
    let source = condition(&format!("${{{{ fromJSON('[{}]').x }}}}", objects.join(",")));
    assert_complete(&within(Duration::from_secs(20), &source));
}

#[test]
fn json_that_is_too_deep_is_reported() {
    let deep = format!("{}{}", "[".repeat(300), "]".repeat(300));
    let found = messages(&condition(&format!("${{{{ fromJSON('{deep}')[0] }}}}")));
    assert!(
        found
            .iter()
            .any(|message| message.contains("nested too deeply")),
        "{found:?}"
    );
}

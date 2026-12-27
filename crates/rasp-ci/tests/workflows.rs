#![expect(
    clippy::unwrap_used,
    clippy::string_slice,
    reason = "a failing test may panic"
)]

use std::path::Path;
use std::time::{Duration, Instant};

use rasp_ci::actions::{Project, lint};
use rasp_ci::shell::NoShellLinter;

#[path = "../../../tests/support/growth.rs"]
mod growth;

const WORKFLOW: &str = r"name: 'CI'
on:
  push: {branches: [main, 'v*']}
  schedule:
    - cron: '0 0 * * *'
env: &env
  A: ${{ github.sha }}
jobs:
  build:
    strategy:
      matrix:
        os: [ubuntu-latest, windows-latest]
    runs-on: ${{ matrix.os }}
    env: *env
    steps:
      - uses: actions/checkout@v4
        with: {fetch-depth: 0}
      - run: |
          echo '${{ toJSON(matrix) }}'
        if: ${{ success() && contains(github.ref, 'main') }}
      - run: >-
          echo folded
          text
";

fn findings(source: &str) -> Vec<(String, usize, usize)> {
    lint(
        source.as_bytes(),
        Path::new("ci.yml"),
        "ci.yml",
        None,
        &NoShellLinter,
    )
    .unwrap()
    .findings
    .into_iter()
    .map(|finding| (finding.rule, finding.line, finding.column))
    .collect()
}

fn job(run: &str) -> String {
    format!("on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: {run}")
}

#[test]
fn a_correct_workflow_has_no_findings() {
    assert_eq!(findings(WORKFLOW), []);
}

#[test]
fn a_block_scalar_may_end_the_file_without_a_line_break() {
    for header in ["|", ">", "|-", ">+"] {
        assert_eq!(findings(&job(&format!("{header}\n          make"))), []);
    }
}

#[test]
fn a_column_after_wide_characters_counts_bytes_like_actionlint() {
    let source = job("echo '日本 ${{ github.event.issue.title }}'\n");
    assert_eq!(findings(&source), [("expression".to_owned(), 6, 31)]);
}

#[test]
fn a_syntax_error_is_one_finding() {
    let found = findings("on: push\njobs:\n  a: [\n");
    assert_eq!(found.len(), 1);
    assert!(found.iter().all(|(rule, _, _)| rule == "syntax-check"));
}

#[test]
fn every_truncated_workflow_is_linted() {
    for (end, _) in WORKFLOW.char_indices() {
        for tail in ["", "'", "[", "{", "&", "*", "\t", "\u{feff}", "${{"] {
            drop(findings(&format!("{}{tail}", &WORKFLOW[..end])));
        }
    }
}

#[test]
fn deep_nesting_is_refused_without_a_crash() {
    let deep = 100_000;
    for source in [
        "[".repeat(deep),
        "{a: ".repeat(deep),
        "- ".repeat(deep),
        job(&format!("${{{{ {} }}}}", "(".repeat(deep))),
        job(&format!("${{{{ {}true }}}}", "!".repeat(deep))),
    ] {
        assert_ne!(findings(&source), []);
    }
}

#[test]
fn nested_aliases_do_not_multiply_the_work() {
    let levels: Vec<String> = (1..40)
        .map(|level| {
            let previous = level - 1;
            format!("a{level}: &a{level} [*a{previous}, *a{previous}]\n")
        })
        .collect();
    let source = format!("a0: &a0 [x, x]\n{}", levels.concat());
    assert_ne!(findings(&source), []);
}

#[test]
fn collections_are_read_down_to_the_limit() {
    for (open, close) in [("[", "]"), ("{a: ", "}")] {
        let matrix = |depth: usize| {
            format!(
                "on: push\njobs:\n  a:\n    strategy:\n      matrix:\n        v: [{}x{}]\n    runs-on: ubuntu-latest\n    steps: [{{run: 'echo ${{{{ toJSON(matrix.v) }}}}'}}]\n",
                open.repeat(depth),
                close.repeat(depth)
            )
        };
        assert_eq!(findings(&matrix(190)), [], "{open}");
        assert_ne!(findings(&matrix(200)), [], "{open}");
    }
}

fn messages(config: &str, source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".github")).unwrap();
    std::fs::write(dir.path().join(".github/actionlint.yaml"), config).unwrap();
    let project = Project::open(dir.path()).unwrap();
    let path = dir.path().join(".github/workflows/ci.yml");
    let checked = lint(
        source.as_bytes(),
        &path,
        "ci.yml",
        Some(&project),
        &NoShellLinter,
    )
    .unwrap();
    let unchecked = checked.unchecked.iter().map(ToString::to_string);
    checked
        .findings
        .into_iter()
        .map(|finding| finding.message)
        .chain(unchecked)
        .collect()
}

fn wide_matrix(rows: usize, excludes: usize) -> String {
    let shared = ["x"; 1_000].join(",");
    let items: Vec<String> = (0..rows)
        .map(|index| format!("{{a: *b, i: {index}, z: 0}}"))
        .collect();
    let removed: Vec<String> = (0..excludes)
        .map(|index| format!("{{v: {{a: *b, i: {rows}, z: '${{{{ github.sha }}}}{index}'}}}}"))
        .collect();
    format!(
        "env:\n  B: &b [{shared}]\non: push\njobs:\n  a:\n    strategy:\n      matrix:\n        v: [{}]\n        exclude: [{}]\n    runs-on: ubuntu-latest\n    steps: [{{run: make}}]\n",
        items.join(","),
        removed.join(",")
    )
}

#[test]
fn an_incomplete_check_is_always_reported() {
    let matrices = |count| wide_matrix(count, count);
    let labels = |count: usize| {
        let labels: Vec<String> = (0..count).map(|index| format!("l{index}")).collect();
        format!(
            "on: push\njobs:\n  a:\n    strategy: {{matrix: {{v: [{}]}}}}\n    runs-on: [{}]\n    steps: [{{run: make}}]\n",
            labels.join(","),
            vec!["'${{ matrix.v }}'"; count].join(",")
        )
    };
    let arguments = |count| {
        job(&format!(
            "${{{{ format('{}'{}) }}}}\n",
            "a".repeat(10 * count),
            ", 1".repeat(count)
        ))
    };
    for (config, large, source) in [
        ("", 1_000, &matrices as &dyn Fn(usize) -> String),
        ("paths: {'**': {ignore: ['.*']}}\n", 1_000, &matrices),
        ("self-hosted-runner: {labels: ['l*']}\n", 20_000, &labels),
    ] {
        let (small, full) = (source(large / 4), source(large));
        let time = |source| {
            let started = Instant::now();
            let found = messages(config, source);
            (started.elapsed(), found)
        };
        let (mut before, mut after) = (Duration::MAX, Duration::MAX);
        let is_bounded = (0..8).any(|_| {
            before = before.min(time(&small).0);
            let (took, found) = time(&full);
            after = after.min(took);
            assert!(
                found
                    .iter()
                    .any(|message| message.contains("too large to check completely")),
                "{config}: {}",
                found.len()
            );
            after < before * 5
        });
        assert!(is_bounded, "{config} {large}: {before:?}, then {after:?}");
    }
    assert!(
        messages("", &arguments(20_000))
            .iter()
            .any(|message| message.contains("too large to check completely"))
    );
    growth::in_a_straight_line("many arguments", 20_000, arguments, |source| {
        drop(messages("", source));
    });
}

#[test]
fn an_end_column_counts_the_bytes_of_a_cut_character() {
    let source = "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps: [{run: \"日本語日本語日本語\", id: \"é\"}]\n";
    let found = lint(
        source.as_bytes(),
        Path::new("ci.yml"),
        "ci.yml",
        None,
        &NoShellLinter,
    )
    .unwrap();
    let ends: Vec<usize> = found
        .findings
        .iter()
        .map(|finding| finding.end_column)
        .collect();
    assert_eq!(ends, [39]);
}

#[test]
fn a_byte_order_mark_is_part_of_the_text_after_the_start_of_the_file() {
    const REST: &str = "    runs-on: ubuntu-latest\n    steps:\n      - run: x\n";
    for start in ["", "---\n", "# c\n", "\n"] {
        let source = format!("\u{feff}{start}on: push\njobs:\n  a:\n{REST}");
        assert_eq!(findings(&source), [], "{start:?}");
    }
    let places = |source: &str| -> Vec<(usize, usize)> {
        findings(source)
            .into_iter()
            .map(|(_, line, column)| (line, column))
            .collect()
    };
    let job = format!("on: push\njobs:\n\u{feff}  a:\n{REST}");
    assert_eq!(places(&job), [(2, 6), (3, 1)]);
    let section = format!("on: push\n\u{feff}jobs:\n  a:\n{REST}");
    assert_eq!(places(&section), [(1, 1), (2, 1)]);
    let first = format!("# c\n\u{feff}on: push\njobs:\n  a:\n{REST}");
    assert_eq!(places(&first), [(2, 1), (2, 1)]);
    let event = format!("on: [push,\n\u{feff}pull_request]\njobs:\n  a:\n{REST}");
    assert_eq!(places(&event), [(2, 1)]);
    for alone in ["\u{feff}\n", "\u{feff}# c\n", "\u{feff}---\n"] {
        let source = format!("on: push\n{alone}jobs:\n  a:\n{REST}");
        assert_eq!(findings(&source).len(), 1, "{alone:?}");
    }
}

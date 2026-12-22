#![expect(
    clippy::unwrap_used,
    clippy::string_slice,
    reason = "a failing test may panic"
)]

use std::path::Path;

use rasp_ci::actions::lint;
use rasp_ci::shell::NoShellLinter;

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

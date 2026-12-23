use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use rasp_ruby::config::{Config, ConfigStore, Environment, Options};
use rasp_ruby::cop::Offense;
use rasp_ruby::runner::{Request, lint, run};

type Case = (
    &'static str,
    fn(usize) -> String,
    &'static str,
    &'static str,
);

fn config() -> Arc<Config> {
    let options = Options {
        force_default_config: true,
        ..Options::default()
    };
    ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap()
}

fn fastest(config: &Config, cop: &str, text: &str) -> Duration {
    (0..2)
        .map(|_| {
            let request = Request {
                only: &[cop],
                ..Request::default()
            };
            let start = Instant::now();
            _ = run("a.rb", text, config, request);
            start.elapsed()
        })
        .min()
        .unwrap()
}

#[test]
fn eight_times_the_code_takes_far_less_than_sixty_four_times_as_long() {
    let config = config();
    let unit = |count: usize, unit: fn(usize) -> String| (0..count).map(unit).collect::<String>();
    let cases: [Case; 14] = [
        (
            "Lint/DuplicateElsifCondition",
            |i| format!("elsif a == {i}\n  c{i}\n"),
            "if b\n  c\n",
            "end\n",
        ),
        (
            "Lint/DuplicateHashKey",
            |i| format!("  {i} => a,\n"),
            "x = {\n",
            "}\n",
        ),
        (
            "Layout/LineContinuationLeadingSpace",
            |_| "  \"a\" \\\n".to_owned(),
            "x =\\\n",
            "  \"b\"\n",
        ),
        (
            "Lint/UselessAssignment",
            |i| format!("  value{i} = 1\n"),
            "def a\n",
            "end\n",
        ),
        (
            "Style/RequireOrder",
            |i| format!("require \"a{}\"\n", 9999 - i),
            "",
            "",
        ),
        ("Style/For", |i| format!("x{i} = ->(a) {{ a }}\n"), "", ""),
        (
            "Style/ConditionalAssignment",
            |i| format!("if a\n  b = {i}\nelse\n  b = 0\nend\n"),
            "",
            "",
        ),
        (
            "Style/RedundantLineContinuation",
            |i| format!("a{i} \\\n  .b\na \\\n  {i}\n"),
            "",
            "",
        ),
        (
            "Style/RedundantSelfAssignmentBranch",
            |i| format!("a = b ? a : {i}\n"),
            "",
            "",
        ),
        (
            "Style/FileWrite",
            |i| format!("File.open(a, 'w') {{ |f| f.write({i}) }}\n"),
            "",
            "",
        ),
        (
            "Lint/MisplacedMagicComment",
            |_| "# encoding: utf-8\n# frozen_string_literal: true\n".to_owned(),
            "a\n",
            "",
        ),
        (
            "Lint/RedundantCopDisableDirective",
            |_| "# rubocop:disable Metrics/AbcSize\na\n".to_owned(),
            "",
            "",
        ),
        ("Lint/Syntax", |i| format!("a{i} = )\n"), "", ""),
        (
            "Layout/RedundantLineBreak",
            |i| format!("a(b,\n  {i})\n"),
            "",
            "",
        ),
    ];
    for (cop, repeated, before, after) in cases {
        let time = |count| {
            let text = format!("{before}{}{after}", unit(count, repeated));
            on_a_worker_stack(|| fastest(&config, cop, &text))
        };
        let (mut few, mut many) = (time(500), time(4000));
        for _ in 0..5 {
            if many < few * 40 {
                break;
            }
            (few, many) = (few.min(time(500)), many.min(time(4000)));
        }
        assert!(
            many < few * 40,
            "{cop} takes {few:?} for 500 and {many:?} for 4000"
        );
    }
}

fn on_a_worker_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let worker = thread::Builder::new().stack_size(64 << 20);
        worker.spawn_scoped(scope, work).unwrap().join().unwrap()
    })
}

fn found(config: &Config, text: &str, only: &[&str]) -> Vec<Offense> {
    let request = Request {
        only,
        ..Request::default()
    };
    on_a_worker_stack(|| run("a.rb", text, config, request).unwrap().offenses)
}

#[test]
fn a_chain_of_ten_thousand_calls_is_checked() {
    let config = config();
    for link in [" + a", ".a", " && a"] {
        let text = format!("x = a{}\n", link.repeat(10_000));
        let found = found(&config, &text, &["Lint/UselessAssignment", "Style/For"]);
        let cops: Vec<_> = found.iter().map(|offense| offense.cop).collect();
        assert_eq!(cops, ["Lint/UselessAssignment"], "{link}");
    }
}

#[test]
fn code_that_is_nested_too_deep_gets_no_advice_about_the_ruby_version() {
    let text = format!("x = a{}\n", " + a".repeat(30_000));
    let config = config();
    let found = on_a_worker_stack(|| lint("a.rb", text.into_bytes(), &config).unwrap());
    let messages: Vec<_> = found
        .offenses
        .iter()
        .map(|offense| &offense.message)
        .collect();
    assert_eq!(messages, ["nested more than 12000 levels deep"]);
}

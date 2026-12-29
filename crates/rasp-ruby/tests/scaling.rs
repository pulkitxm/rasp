use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use rasp_ruby::config::{Config, ConfigStore, Environment, Options};
use rasp_ruby::cop::Offense;
use rasp_ruby::runner::{Request, lint, run};

const DIRECTIVES: &str = "Lint/RedundantCopDisableDirective";

type Case = (
    &'static str,
    fn(usize) -> String,
    &'static str,
    &'static str,
);

fn config() -> Arc<Config> {
    load(Options {
        force_default_config: true,
        ..Options::default()
    })
}

fn config_of(name: &str) -> Arc<Config> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    load(Options {
        config: Some(dir.join(name)),
        ..Options::default()
    })
}

fn load(options: Options) -> Arc<Config> {
    ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap()
}

fn scattered_name(number: usize) -> String {
    let mut state = number as u64 + 1;
    let letters = (0..6 + number % 7).map(|_| {
        state = state.wrapping_mul(6_364_136_223_846_793_005) ^ (state >> 29);
        char::from(b'a' + (state >> 40) as u8 % 26)
    });
    letters.chain(['_']).collect()
}

fn reordered_name(number: usize) -> String {
    let mut letters: Vec<char> = "abcdefgh".chars().collect();
    let mut left = number;
    let taken = (1..=letters.len()).rev().map(|choices| {
        let letter = letters.remove(left % choices);
        left /= choices;
        letter
    });
    taken.collect()
}

fn fastest(config: &Config, cop: &str, text: &str) -> Duration {
    let only = [cop];
    let request = Request {
        only: if cop == DIRECTIVES { &[] } else { &only },
        ..Request::default()
    };
    let path = match cop.split('/').next() {
        Some("Minitest") => Some("a_test.rb"),
        Some("Rake") => Some("Rakefile"),
        Some("RSpec") => Some("a_spec.rb"),
        _ => None,
    };
    let needs_offenses = path.is_some() || cop == DIRECTIVES;
    (0..2)
        .map(|_| {
            let start = Instant::now();
            let outcome = run(path.unwrap_or("a.rb"), text, config, request);
            let elapsed = start.elapsed();
            if cop == "Lint/Syntax" {
                assert!(outcome.is_err());
            } else {
                let is_empty = outcome.unwrap().offenses.is_empty();
                assert!(!(needs_offenses && is_empty), "{cop}");
            }
            elapsed
        })
        .min()
        .unwrap()
}

#[test]
fn eight_times_the_code_takes_far_less_than_sixty_four_times_as_long() {
    let config = config_of("scaling.yml");
    let core = config_of("directive_scaling.yml");
    let unit = |count: usize, unit: fn(usize) -> String| (0..count).map(unit).collect::<String>();
    let cases: [Case; 30] = [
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
            "Lint/UselessAssignment",
            |i| format!("  valueName{i} = 1\n"),
            "def a\n",
            "end\n",
        ),
        (
            "Lint/UselessAssignment",
            |i| format!("  {} = 1\n", scattered_name(i)),
            "def a\n",
            "end\n",
        ),
        (
            "Lint/UselessAssignment",
            |i| format!("  {} = 1\n", reordered_name(i)),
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
            "Style/RedundantLineContinuation",
            |_| "puts $\\\nputs a\n".to_owned(),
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
            DIRECTIVES,
            |_| "# rubocop:disable Metrics/AbcSize\na\n".to_owned(),
            "",
            "",
        ),
        (
            "Style/MethodCallWithoutArgsParentheses",
            |_| "_c.b()\n".to_owned(),
            "_c = 1\n",
            "",
        ),
        (
            "Style/MethodCallWithoutArgsParentheses",
            |i| format!("  b{i}(*).c()\n"),
            "def a(*)\n",
            "end\n",
        ),
        (
            "Style/RedundantParentheses",
            |i| format!("a{i} = (b)\ncase b\nin (c)\n  d\nend\n"),
            "",
            "",
        ),
        (
            "Layout/HeredocIndentation",
            |_| "a(<<~X)\n\tb\nX\n".to_owned(),
            "",
            "",
        ),
        (
            "Layout/HeredocIndentation",
            |_| "a(<<~X) # c\n\tb\nX\n".to_owned(),
            "",
            "",
        ),
        ("Style/YodaExpression", |i| format!("1 + a{i}\n"), "", ""),
        (
            "Style/MethodCallWithoutArgsParentheses",
            |i| format!("  a{i}: b{i}(),\n"),
            "c = {\n",
            "}\nd\n",
        ),
        ("Lint/Syntax", |i| format!("a{i} = )\n"), "", ""),
        (
            "Minitest/GlobalExpectations",
            |i| format!("  a{i}.must_equal {i}\n"),
            "it 'a' do\n",
            "end\n",
        ),
        (
            "Rake/Desc",
            |i| format!("task :a do\n  b{i}\nend\n"),
            "",
            "",
        ),
        (
            "RSpec/IteratedExpectation",
            |i| format!("  a{i}.each {{ |b| expect(b).to eq({i}) }}\n"),
            "it 'a' do\n",
            "end\n",
        ),
        (
            "RSpec/LeadingSubject",
            |i| format!("  subject(:b{i}) {{ {i} }}\n"),
            "describe 'a' do\n  let(:a) { 1 }\n",
            "end\n",
        ),
        (
            "Sorbet/SelectByIsA",
            |i| format!("a{i}.select {{ |b| b.is_a?(C) }}\n"),
            "",
            "",
        ),
        (
            "Layout/RedundantLineBreak",
            |i| format!("a(b,\n  {i})\n"),
            "",
            "",
        ),
    ];
    for (cop, repeated, before, after) in cases {
        let config = if cop == DIRECTIVES { &core } else { &config };
        let time = |count| {
            let text = format!("{before}{}{after}", unit(count, repeated));
            on_a_worker_stack(|| fastest(config, cop, &text))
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

#[test]
fn a_finding_in_each_of_many_nested_statements_is_checked_once() {
    let config = config_of("scaling.yml");
    for (cop, opening) in [
        ("Style/MethodCallWithoutArgsParentheses", "if a()\nb\n"),
        ("Style/RedundantParentheses", "if (a)\nb\n"),
        ("Style/RedundantLineContinuation", "a(b) \\\n  .c do\nd\n"),
    ] {
        let time = |depth| {
            let (openings, ends) = (opening.repeat(depth), "end\n".repeat(depth));
            let text = format!("{openings}{}{ends}a\n", "b\n".repeat(3000));
            on_a_worker_stack(|| fastest(&config, cop, &text))
        };
        let (mut few, mut many) = (time(25), time(200));
        for _ in 0..5 {
            if many < few * 5 {
                break;
            }
            (few, many) = (few.min(time(25)), many.min(time(200)));
        }
        assert!(
            many < few * 5,
            "{cop} takes {few:?} for 25 levels and {many:?} for 200"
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

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use rasp_ruby::config::{ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::parse::{Parsed, parse};
use rasp_ruby::runner::{Error, Outcome, Request, run};
use rasp_ruby::source::Source;

#[path = "../../../tests/support/growth.rs"]
mod growth;

fn try_correct(config: &str, text: &str) -> Result<Outcome, Error> {
    let options = ConfigOptions {
        config: Some(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join(config),
        ),
        ..ConfigOptions::default()
    };
    let config = ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap();
    let request = Request {
        options: Options {
            autocorrect: true,
            ..Options::default()
        },
        ..Request::default()
    };
    run("a.rb", text, &config, request)
}

fn with_large_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = thread::Builder::new().stack_size(64 << 20).spawn(work);
    thread.unwrap().join().unwrap()
}

fn errors(text: String) -> Vec<(u32, String)> {
    with_large_stack(move || {
        let source = Source::new("a.rb", text);
        let Parsed { tree, errors, .. } = parse(&source, 27);
        assert!(tree.root().is_none());
        errors
            .into_iter()
            .map(|error| (error.begin, error.message))
            .collect()
    })
}

fn correct(text: &str) -> Outcome {
    try_correct("safety.yml", text).unwrap()
}

fn assert_reported_only(text: &str, cop: &str) {
    let outcome = correct(text);
    assert_eq!(outcome.offenses.len(), 1, "{text}");
    assert_eq!(outcome.offenses[0].cop, cop, "{text}");
    assert_eq!(outcome.output, None, "{text}");
}

#[test]
fn corrections_that_break_a_regular_expression_are_not_applied() {
    let class = "Style/RedundantRegexpCharacterClass";
    assert_reported_only("x = /[a] +/x\n", class);
    assert_reported_only("x = /\\u{61 62}+[a]abcdef/\n", class);
    assert_reported_only(
        "x = /\\u{61 62}+\\:abcdef/\n",
        "Style/RedundantRegexpEscape",
    );
    let output = correct("x = /\\u{61 62}[a]\\:/\n").output;
    assert_eq!(output.as_deref(), Some("x = /\\u{61 62}a:/\n"));
}

#[test]
fn corrections_that_break_a_literal_are_not_applied() {
    for (cop, text) in [
        ("Style/RedundantRegexpArgument", "x.split(/\"\\n/)\n"),
        ("Style/RedundantRegexpArgument", "x.split(/'\\n/)\n"),
        (
            "Style/RedundantRegexpConstructor",
            "foo if Regexp.new(/a/)\n",
        ),
        ("Style/RedundantRegexpConstructor", "!Regexp.new(/a/)\n"),
        ("Style/RedundantStringEscape", "x = \"\\\\#\\{x}\"\n"),
        ("Style/RedundantStringEscape", "x = %W[a\\\tb]\n"),
        ("Style/RedundantStringEscape", "x = <<~A\n  \\  a\n  b\nA\n"),
    ] {
        assert_reported_only(text, cop);
    }
}

#[test]
fn corrections_that_lose_or_change_a_value_are_not_applied() {
    for (cop, text) in [
        (
            "Style/RedundantSelfAssignmentBranch",
            "x = foo ? x : <<~A\n  a\nA\n",
        ),
        (
            "Style/RedundantSelfAssignmentBranch",
            "x = if foo\n  x\nelse\n  return\nend\n",
        ),
        (
            "Style/RedundantSelfAssignmentBranch",
            "x = if foo\n  x\nelse\n  y and z\nend\n",
        ),
        (
            "Style/RedundantSelfAssignmentBranch",
            "x = if foo\n  x\nelse\n  y if z\nend\n",
        ),
        (
            "Style/RedundantStructKeywordInit",
            "Struct.new(:a, **x, keyword_init: true)\n",
        ),
        (
            "Style/RedundantStructKeywordInit",
            "Struct.new(:a, {keyword_init: true})\n",
        ),
        ("Style/SwapValues", "tmp = x\nx = y\ny = tmp\nfoo(tmp)\n"),
        ("Style/YodaExpression", "2.*(x + y)\n"),
        ("Style/YodaExpression", "1 + x = 5\n"),
        ("Style/YodaExpression", "foo A | {a: 1}\n"),
        (
            "Style/SingleLineDoEndBlock",
            "foo do bar(<<~A) end.baz\n  a\nA\n",
        ),
    ] {
        assert_reported_only(text, cop);
    }
}

#[test]
fn corrections_that_break_a_block_are_not_applied() {
    for (cop, text) in [
        ("Style/SelectByKind", "x.select { |y| y.is_a?(y.z) }\n"),
        (
            "Style/SelectByRange",
            "x.select { |y| (1..y.z).cover?(y) }\n",
        ),
        (
            "Style/SelectByRange",
            "x.select { |y| y.between?(a ? 1 : 2, 3) }\n",
        ),
        (
            "Style/SelectByRange",
            "x.find(z) { |y| y.between?(1, 2) }\n",
        ),
        ("Style/SelectByRegexp", "x.select { |y| /a#{y}/ =~ y }\n"),
        ("Style/SelectByRegexp", "x.select { |y| y.match?(\"a\") }\n"),
        (
            "Style/SingleLineBlockParams",
            "x.reduce { |a, b| a += b }\n",
        ),
        (
            "Style/SingleLineBlockParams",
            "x.reduce { |a, b| foo { |b| a + b } }\n",
        ),
        (
            "Style/SingleLineBlockParams",
            "acc = 1\nx.reduce { |a, b| a + b + acc }\n",
        ),
        (
            "Style/SingleLineBlockParams",
            "def foo(x)\n  x.reduce { |x, y| x + y }\nend\n",
        ),
    ] {
        assert_reported_only(text, cop);
    }
}

#[test]
fn corrections_that_change_the_called_method_are_not_applied() {
    for (cop, text) in [
        (
            "Style/SendWithLiteralMethodName",
            "foo.public_send :bar, {a: 1}\n",
        ),
        (
            "Style/SendWithLiteralMethodName",
            "foo::public_send(:Bar)\n",
        ),
        (
            "Style/SendWithLiteralMethodName",
            "foo = public_send(:foo)\n",
        ),
        (
            "Style/SendWithLiteralMethodName",
            "foo = 1\npublic_send(:foo)\nbar\n",
        ),
        (
            "Style/SendWithLiteralMethodName",
            "a do |foo|\n  public_send(:foo)\n  b\nend\n",
        ),
        ("Style/SendWithLiteralMethodName", "public_send(:Foo)\n"),
        (
            "Style/SendWithLiteralMethodName",
            "a { b; public_send(:it) }\n",
        ),
        (
            "Style/SendWithLiteralMethodName",
            "a { b; public_send(:_1) }\n",
        ),
        (
            "Style/SendWithLiteralMethodName",
            "a\nb { c = public_send(:it) }\nd\n",
        ),
        (
            "Style/StaticClass",
            "class Foo\n  def self.bar\n    new\n  end\nend\n",
        ),
        (
            "Style/StaticClass",
            "class Foo\n  def baz.bar\n    1\n  end\nend\n",
        ),
        (
            "Style/StaticClass",
            "class Foo\n  class << Baz\n    def bar\n      1\n    end\n  end\nend\n",
        ),
        (
            "Style/SuperArguments",
            "def foo(bar, &baz)\n  super(bar, &:baz)\nend\n",
        ),
        (
            "Style/SuperArguments",
            "def foo(bar, &)\n  super(bar, &baz)\nend\n",
        ),
    ] {
        assert_reported_only(text, cop);
    }
}

#[test]
fn a_call_that_would_become_a_local_variable_in_a_header_is_left_alone() {
    for header in [
        "class Foo < x()",
        "class Foo < Struct.new(x())",
        "class x()::Foo",
        "module x()::Foo",
        "class << x()",
        "def (x()).foo",
    ] {
        let is_reported = |text: &str| {
            let offenses = correct(text).offenses;
            let mut cops = offenses.iter().map(|offense| offense.cop);
            cops.any(|cop| cop == "Style/MethodCallWithoutArgsParentheses")
        };
        assert!(is_reported(&format!("{header}\n  y\nend\n")), "{header}");
        assert!(
            !is_reported(&format!("x = 1\n{header}\n  y\nend\n")),
            "{header}"
        );
    }
}

#[test]
fn a_header_is_checked_without_the_heredoc_after_its_class() {
    let is_reported = |text: &str, name: &str| {
        let offenses = correct(text).offenses;
        offenses.iter().any(|offense| offense.cop == name)
    };
    assert!(is_reported(
        "class Foo\n  class << (bar)\n  end\n  a(<<~X); end\n  t\nX\n",
        "Style/RedundantParentheses"
    ));
    assert!(!is_reported(
        "class foo()::A\n  a(<<~X); end\n  t\nX\n",
        "Style/MethodCallWithoutArgsParentheses"
    ));
}

#[test]
fn parentheses_that_keep_a_condition_next_to_its_method_are_left_alone() {
    for text in [
        "def c = (a # why\n) if z\nb\n",
        "def c = (a # why\n) if z\n",
        "x { def c = (a # why\n) if z }\n",
        "foo(def c = (a # why\n), 1)\n",
    ] {
        assert_eq!(correct(text).output, None, "{text}");
    }
}

#[test]
fn a_contradictory_configuration_is_an_error() {
    let error = try_correct("misconfigured.yml", "x = 1\n").unwrap_err();
    assert_eq!(
        error,
        Error::Config(
            "The `Naming/PredicatePrefix` cop is misconfigured. Prefix has_ must be included in \
             NamePrefix because it is included in ForbiddenPrefixes."
                .to_owned()
        )
    );
}

#[test]
fn code_that_is_nested_too_deep_is_an_error() {
    for text in [
        format!("x = {}1{}\n", "(".repeat(20_000), ")".repeat(20_000)),
        format!("x = {}{}\n", "[".repeat(20_000), "]".repeat(20_000)),
        format!("x = {}\n", "(".repeat(20_000)),
        format!(
            "def a = 1\nx = {}{}\n{}",
            "[".repeat(20_000),
            "]".repeat(20_000),
            "def b = 1\n".repeat(100)
        ),
        format!("x = {}1{}\n", "\"#{".repeat(20_000), "}\"".repeat(20_000)),
        format!("x = a{}\n", ".b".repeat(20_000)),
        format!("x = {}a\n", "a + ".repeat(20_000)),
        format!("x = {}a\n", "a && ".repeat(20_000)),
        format!("x = {}a\n", "!".repeat(20_000)),
        format!("{}{}\n", "if a\n".repeat(20_000), "end\n".repeat(20_000)),
        format!("x = {}1{}\n", "{a: ".repeat(20_000), "}".repeat(20_000)),
    ] {
        let result = with_large_stack(move || try_correct("safety.yml", &text));
        assert!(matches!(result, Err(Error::Syntax(_))), "{result:?}");
    }
}

#[test]
fn a_rejected_construct_in_extremely_nested_code_is_one_error() {
    for text in [
        format!(
            "def f = 1\n{}{}\n",
            "[".repeat(400_000),
            "]".repeat(400_000)
        ),
        format!("{}\ndef f = 1\n", "(".repeat(400_000)),
        format!("{}\ndef f = 1\n", "-> { ".repeat(200_000)),
        format!("def f = 1\nx = {}a\n", "a + ".repeat(400_000)),
        format!("x = a{}\ndef f = 1\n", ".b".repeat(400_000)),
    ] {
        let begin = Instant::now();
        let message = "nested more than 1000 levels deep".to_owned();
        assert_eq!(errors(text), [(0, message)]);
        assert!(begin.elapsed() < Duration::from_secs(60));
    }
}

#[test]
fn rejected_constructs_around_1000_levels_are_all_listed() {
    for (open, close, begin) in [
        ("[", "]", 2017),
        ("(", ")", 2017),
        ("-> { ", "}", 6017),
        ("if a\n", "end\n", 9017),
    ] {
        let nested = format!("{}{}", open.repeat(1000), close.repeat(1000));
        let message = "unexpected token tEQL".to_owned();
        assert_eq!(
            errors(format!("def f = 1\n{nested}\ndef g = 1\n")),
            [(6, message.clone()), (begin, message)]
        );
    }
}

#[test]
fn a_long_list_of_data_takes_no_square_time() {
    let source = |count: usize| {
        let pairs: String = (0..count).map(|key| format!("  a{key}: 1,\n")).collect();
        Source::new("a.rb", format!("x = {{\n{pairs}}}\n"))
    };
    growth::in_a_straight_line("pairs", 40_000, source, |source| {
        assert!(parse(source, 34).is_valid());
    });
}

#[test]
fn the_text_of_literals_is_never_corrected() {
    for (cop, text) in [
        ("Layout/TrailingWhitespace", "x = \"a  \n  b\"\n"),
        ("Layout/TrailingWhitespace", "x = /a \nb/x\n"),
        (
            "Layout/TrailingWhitespace",
            "x = <<-A\n    a\n  \n    b\nA\n",
        ),
        ("Layout/HeredocIndentation", "x = <<~A\n\ta\n        b\nA\n"),
    ] {
        assert_reported_only(text, cop);
    }
    for (text, expected) in [
        ("x = \"a#{[1,  \n2]}\"\n", "x = \"a#{[1,\n2]}\"\n"),
        ("x = <<~A\n\ta\n\tb\nA\n", "x = <<~A\n  a\n  b\nA\n"),
        ("x = <<~A\n  a\n  \n  b\nA\n", "x = <<~A\n  a\n\n  b\nA\n"),
    ] {
        assert_eq!(correct(text).output.as_deref(), Some(expected));
    }
}

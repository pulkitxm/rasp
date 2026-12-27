use std::path::Path;

use rasp_ruby::config::{ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::runner::{Request, run};

fn assert_reported_only(cases: &[(&str, &str)]) {
    let options = ConfigOptions {
        config: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/every_plugin.yml")),
        ..ConfigOptions::default()
    };
    let config = ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap();
    for (cop, text) in cases {
        let cop = format!("Minitest/{cop}");
        let request = Request {
            only: &[&cop],
            options: Options {
                autocorrect: true,
                ..Options::default()
            },
            ..Request::default()
        };
        let outcome = run("a_test.rb", text, &config, request).unwrap();
        assert_eq!(outcome.offenses.len(), 1, "{cop} {text}");
        assert_eq!(outcome.output, None, "{cop} {text}");
    }
}

#[test]
fn corrections_that_drop_an_argument_or_a_comment_are_not_applied() {
    assert_reported_only(&[
        ("AssertRespondTo", "assert(a.respond_to?(:b, true))\n"),
        ("RedundantMessageArgument", "assert_nil(*a, nil)\n"),
        ("AssertOperator", "assert(a[:b] = 1)\n"),
        ("AssertOperator", "assert(a > b, c, d)\n"),
        ("AssertEmpty", "assert(a.empty? { b })\n"),
        ("AssertInDelta", "assert_equal(1.0, a, b, c)\n"),
        ("AssertInDelta", "assert_equal(1.0, # why\n  a)\n"),
        ("AssertIncludes", "assert(a # why\n  .include?(b))\n"),
        ("AssertNil", "assert_equal(nil, # why\n  a)\n"),
        ("AssertSilent", "assert_output('', # why\n  '') { a }\n"),
        ("GlobalExpectations", "-> { # why\n  a\n}.must_raise B\n"),
        ("GlobalExpectations", "->(x) { a }.must_raise B\n"),
        (
            "RedundantMessageArgument",
            "assert_equal(a, b, # why\n  nil)\n",
        ),
    ]);
}

#[test]
fn corrections_that_change_the_called_method_are_not_applied() {
    assert_reported_only(&[
        ("AssertEmpty", "assert(a&.empty?)\n"),
        ("AssertIncludes", "foo.assert(a.include?(b))\n"),
        ("AssertPredicate", "assert block_given?\n"),
        ("AssertPathExists", "assert Foo::File.exist?(a)\n"),
        ("AssertIncludes", "assert a.include?(b do x end)\n"),
        ("GlobalExpectations", "proc { a }.must_raise B\n"),
        ("GlobalExpectations", "a.must_raise B\n"),
        ("Focus", "focus { a }\n"),
        ("Focus", "a = focus\n"),
        ("Focus", "focus.it('a') { b }\n"),
    ]);
}

#[test]
fn corrections_that_change_the_result_of_an_assertion_are_not_applied() {
    assert_reported_only(&[
        ("AssertEqual", "assert a == nil\n"),
        ("AssertMatch", "assert a =~ b\n"),
        ("AssertMatch", "assert a =~ /(b)/\nfoo($1)\n"),
        ("RefuteMatch", "refute a =~ /(b)/\nfoo(Regexp.last_match)\n"),
        ("AssertOperator", "assert a =~ b\nfoo($~)\n"),
        ("AssertEmptyLiteral", "assert_equal({ **a }, b)\n"),
        ("AssertNil", "assert_equal(nil, *a)\n"),
        ("RefuteInDelta", "refute_equal 1.0, nil\n"),
        ("LiteralAsActualArgument", "assert_equal(*a, 1)\n"),
        ("LiteralAsActualArgument", "assert_equal a, `ls`\n"),
        ("RedundantMessageArgument", "assert_equal(a, nil, nil)\n"),
        ("GlobalExpectations", "-> { return a }.must_raise B\n"),
    ]);
}

#[test]
fn corrections_that_break_the_code_are_not_applied() {
    assert_reported_only(&[
        ("AssertNil", "assert_equal nil, { a: 1 }\n"),
        ("AssertMatch", "assert a =~ / b/\n"),
        ("AssertIncludes", "assert(a.include?(b.c d))\n"),
        ("AssertIncludes", "assert(a.include?(b: 1), 'c')\n"),
        ("AssertKindOf", "assert a.is_a?(b: 1)\n"),
        ("AssertPredicate", "assert(def a?; end)\n"),
        ("Focus", "focus(it('a') { b })\n"),
        ("Focus", "focus *a\n"),
        ("RedundantMessageArgument", "flunk(nil,)\n"),
        (
            "GlobalExpectations",
            "-> do\n  a\nrescue B\n  c\nend.must_raise B\n",
        ),
        ("GlobalExpectations", "-> { a <<~B }.must_raise C\n  b\nB\n"),
    ]);
}

fn in_test_class(body: &str) -> String {
    format!("class FooTest < Minitest::Test\n{body}\nend\n")
}

#[test]
fn corrections_that_change_a_test_class_are_not_applied() {
    for (cop, body) in [
        (
            "TestMethodName",
            "  def a; assert b; end\n  def test_a; end",
        ),
        ("TestMethodName", "  def a; assert b; end\n  def c; a; end"),
        ("TestMethodName", "  def a; assert b; end\n  before :a"),
        ("TestMethodName", "  def a\n    super\n    assert b\n  end"),
        ("TestMethodName", "  def a=; assert b; end"),
        ("ReturnInTestMethod", "  def test_a\n    return b\n  end"),
        (
            "ReturnInTestMethod",
            "  def test_a\n    def b\n      return\n    end\n  end",
        ),
        ("LifecycleHooksOrder", "  def teardown; end; def setup; end"),
        (
            "LifecycleHooksOrder",
            "  def test_a; end\n  private\n  def setup; end",
        ),
        (
            "LifecycleHooksOrder",
            "  def teardown; end\n  a = 1\n  def setup; end",
        ),
        (
            "LifecycleHooksOrder",
            "  sig { void }\n  def test_a; end\n  def setup; end",
        ),
        (
            "LifecycleHooksOrder",
            "  def teardown; end\n  def setup; <<~A; end\n    b\n  A",
        ),
        (
            "LifecycleHooksOrder",
            "  # rubocop:disable Foo/Bar\n  def teardown; end\n  def setup; end",
        ),
    ] {
        assert_reported_only(&[(cop, &in_test_class(body))]);
    }
}

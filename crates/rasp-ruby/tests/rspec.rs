use std::path::Path;

use rasp_ruby::config::{Config, ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::runner::{Outcome, Request, run};

fn config(name: &str) -> impl std::ops::Deref<Target = Config> {
    let options = ConfigOptions {
        config: Some(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join(name),
        ),
        ..ConfigOptions::default()
    };
    ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap()
}

fn correct(config: &Config, cop: &str, text: &str) -> Outcome {
    let request = Request {
        only: &[&format!("RSpec/{cop}")],
        options: Options {
            autocorrect: true,
            ..Options::default()
        },
        ..Request::default()
    };
    run("spec/a_spec.rb", text, config, request).unwrap()
}

fn assert_reported_only(name: &str, cases: &[(&str, &str)]) {
    let config = config(name);
    let mut failures = Vec::new();
    for (cop, text) in cases {
        let outcome = correct(&config, cop, text);
        if outcome.offenses.is_empty() || outcome.output.is_some() {
            failures.push(format!("{cop}\n{text}{:?}\n", outcome.output));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn assert_messages(name: &str, cases: &[(&str, &str, &str)]) {
    let config = config(name);
    for (path, text, message) in cases {
        let outcome = run(path, text, &config, Request::default()).unwrap();
        let found: Vec<_> = outcome
            .offenses
            .iter()
            .map(|found| &found.message)
            .collect();
        let expected: Vec<_> = message.split_terminator(" ; ").collect();
        assert_eq!(found, expected, "{path}\n{text}");
    }
}

#[test]
fn corrections_that_change_the_program_are_not_applied() {
    let cases = [
        ("Eq", "expect(foo).to be == { a: 1 }\n"),
        ("Eq", "expect(foo).to be ==\n  1\n"),
        ("ImplicitExpect", "it { should == 1 }\n"),
        (
            "ChangeByZero",
            "expect { foo }.not_to change { Foo.bar }.by(0)\n",
        ),
        (
            "ChangeByZero",
            "expect { will_not change { foo.bar }.by(0) }.to raise_error\n",
        ),
        (
            "ReceiveNever",
            "expect { expect(foo).not_to receive(:bar).never }.to raise_error\n",
        ),
        ("VerifiedDoubleReference", "instance_double('resource')\n"),
        (
            "ExampleWording",
            "it \"should #{x ? 'a' : 'b'} do\" do\nend\n",
        ),
        (
            "ExcessiveDocstringSpacing",
            "it \"does #{x  +  1} \" do\nend\n",
        ),
        (
            "ExcessiveDocstringSpacing",
            "it \"adds #@x  things\" do\nend\n",
        ),
        (
            "ExcessiveDocstringSpacing",
            "it \"adds #$1  things\" do\nend\n",
        ),
        ("ExampleWording", "it \"should #$z things\" do\nend\n"),
        ("MatchArray", "expect(a).to match_array([1], 2)\n"),
        ("ReturnFromStub", "allow(Foo).to(receive(:bar)) { 1 }\n"),
        (
            "ReturnFromStub",
            "allow(Foo).to receive(:bar) { <<~X }\n  a\nX\n",
        ),
        (
            "ReturnFromStub",
            "allow(Foo).to receive(:bar) do\n  1\n  2\nend\n",
        ),
        (
            "Yield",
            "allow(Foo).to(receive(:bar)) { |&block| block.call }\n",
        ),
        (
            "LeadingSubject",
            "describe 'x' do\n  let(:a) { 1 }\n  if foo\n    subject { 1 }\n  end\nend\n",
        ),
        (
            "LeadingSubject",
            "describe 'x' do\n  let(:a) { 1 }; subject { 1 }\nend\n",
        ),
        (
            "ScatteredSetup",
            "describe 'x' do\n  before { a }\n  if foo\n    before { b }\n  end\nend\n",
        ),
        (
            "ScatteredSetup",
            "describe 'x' do\n  before { |x| a(x) }\n  before { |y| b(y) }\nend\n",
        ),
        (
            "ScatteredSetup",
            "describe 'x' do\n  before { a <<~X }\n    a\n  X\n  before { b }\nend\n",
        ),
        (
            "ScatteredSetup",
            "describe 'x' do\n  before { a }\n  before { b <<~X }\n    a\n  X\nend\n",
        ),
        (
            "ScatteredSetup",
            "describe 'x' do\n  before { a }; before { b }\nend\n",
        ),
        (
            "ScatteredLet",
            "describe 'x' do\n  let(:a) { 1 }\n  before { foo }\n  let!(:b) { 1 }\nend\n",
        ),
        (
            "EmptyHook",
            "describe 'x' do\n  # foo\n  before { }; it { }\nend\n",
        ),
        ("EmptyHook", "x = before { }\n"),
        (
            "EmptyLineAfterExample",
            "describe Foo do\n  it { a }; x = <<~X\n    a\n  X\n  b\nend\n",
        ),
        ("EmptyExampleGroup", "RSpec.describe('x') { }.run\n"),
        (
            "PredicateMatcher",
            "expect(a.b? do |c| c end).to be_truthy, 'd'\n",
        ),
        ("PredicateMatcher", "expect(a.b? 1).to be_truthy, 'c'\n"),
        ("Output", "puts 'x' if foo\n"),
        ("Output", "foo || puts('x')\n"),
        ("Output", "puts <<~X\n  a\nX\n"),
        (
            "SingleArgumentMessageChain",
            "allow(foo).to receive_message_chain bar: 42\n",
        ),
        ("SubjectDeclaration", "let :subject do\n  1\nend\n"),
        ("SortMetadata", "it 'x', :b, :a, { c: 1 } do\nend\n"),
        ("SortMetadata", "it 'x', b: 1, **foo, a: 2 do\nend\n"),
        (
            "MultipleSubjects",
            "describe 'x' do\n  subject { 1 }; subject { 2 }\nend\n",
        ),
        (
            "MultipleSubjects",
            "describe 'x' do\n  subject! { 1 }\n  subject { 2 }\nend\n",
        ),
        ("RedundantAround", "foo = around(&:run)\n"),
        ("RedundantPredicateMatcher", "expect(foo).to be_all(bar)\n"),
        (
            "ReceiveMessages",
            "allow(foo).to receive(:a).and_return(1); bar\nallow(foo).to receive(:b).and_return(2)\n",
        ),
        (
            "HooksBeforeExamples",
            "describe 'x' do\n  it { a }; before { b }\nend\n",
        ),
        (
            "LetBeforeExamples",
            "describe 'x' do\n  it { a }; let(:b) { 1 }\nend\n",
        ),
        (
            "EmptyLineAfterSubject",
            "describe 'x' do\n  subject { a }; let(:b) { 1 }\nend\n",
        ),
        (
            "PredicateMatcher",
            "expect(foo.bar?(<<~X))\n  a\nX\n  .to be_truthy\n",
        ),
    ];
    assert_reported_only("every_plugin.yml", &cases);
}

#[test]
fn corrections_of_other_styles_that_change_the_program_are_not_applied() {
    let cases = [
        ("PredicateMatcher", "expect(a + b).to be_something\n"),
        ("PredicateMatcher", "expect(foo).to be_\n"),
        (
            "ReturnFromStub",
            "foo { allow(foo).to receive(:a).and_return(1) { 2 } }\n",
        ),
        (
            "ReturnFromStub",
            "allow(foo).to receive(:a) { |b| b }.and_return(1)\n",
        ),
        (
            "ReturnFromStub",
            "allow(foo).to receive(:a).with(1, &b).and_return(1)\n",
        ),
        ("PredicateMatcher", "expect(foo = 1).to be_nil\n"),
        ("PredicateMatcher", "expect(1..2).to include(x)\n"),
        ("PredicateMatcher", "expect(a: 1).to include(x)\n"),
        (
            "DescribedClass",
            "describe Foo do\n  it { bar.described_class }\nend\n",
        ),
        (
            "PredicateMatcher",
            "expect(foo)\n  .to be_bar(<<~X)\n    a\n  X\n",
        ),
        ("MetadataStyle", "it 'x', :\"a-b\" do\nend\n"),
        ("MetadataStyle", "it 'x', :a, foo do\nend\n"),
        (
            "ReturnFromStub",
            "allow(Foo).to receive(:bar).and_return(<<~X)\n  a\nX\n",
        ),
        ("ExpectChange", "expect { x }.to change(a + b, :c)\n"),
        ("ExpectChange", "expect { x }.to change(Foo, 'a b')\n"),
    ];
    assert_reported_only("rspec_options.yml", &cases);
}

#[test]
fn the_path_of_a_file_decides_what_is_checked() {
    let cases = [
        ("spec/foo_spec.rb", "describe Foo do\nend\n", ""),
        (
            "spec/bar_spec.rb",
            "describe Foo do\nend\n",
            "Spec path should end with `foo*_spec.rb`.",
        ),
        (
            "spec/foo_test.rb",
            "describe Foo do\nend\n",
            "Spec path should end with `_spec.rb`.",
        ),
        ("lib/foo_spec.rb", "describe Foo do\nend\n", ""),
        (
            "lib/foo.rb",
            "describe Foo do\nexpect_any_instance_of(Foo)\nend\n",
            "",
        ),
        (
            "spec/support/foo.rb",
            "expect_any_instance_of(Foo)\n",
            "Avoid stubbing using `expect_any_instance_of`.",
        ),
        ("spec/factories.rb", "expect_any_instance_of(Foo)\n", ""),
        (
            "a/spec/factories/x/a.rb",
            "expect_any_instance_of(Foo)\n",
            "",
        ),
        (
            "spec/routing/a_spec.rb",
            "describe Foo do\nexpect_any_instance_of(Foo)\nend\n",
            "Avoid stubbing using `expect_any_instance_of`.",
        ),
        (
            "spec/some/class/method_name_spec.rb",
            "describe Some::Class, '#method_name?' do\nend\n",
            "",
        ),
        (
            "spec/some/class_method_name_spec.rb",
            "describe Some::Class, '#method_name?' do\nend\n",
            "",
        ),
        (
            "spec/some/class_spec.rb",
            "describe Some::Class, '#method_name?' do\nend\n",
            "Spec path should end with `some/class*method_name*_spec.rb`.",
        ),
        (
            "spec/some/classes_spec.rb",
            "describe Some::Class do\nend\n",
            "Spec path should end with `some/class*_spec.rb`.",
        ),
        (
            "spec/some/class/_foo_spec.rb",
            "describe Some::Class do\nend\n",
            "",
        ),
        (
            "spec/rubocop/cop/r_spec/x_spec.rb",
            "describe RuboCop::Cop::RSpec::X do\nend\n",
            "Spec path should end with `rubocop/cop/rspec/x*_spec.rb`.",
        ),
        (
            "spec/rubocop/cop/rspec/x_spec.rb",
            "describe RuboCop::Cop::RSpec::X do\nend\n",
            "",
        ),
        (
            "spec/http_server2_spec.rb",
            "describe HTTPServer2 do\nend\n",
            "",
        ),
        (
            "spec/outer/inner_spec.rb",
            "module Outer\ndescribe Inner do\nend\nend\n",
            "",
        ),
        (
            "spec/inner_spec.rb",
            "module Outer\ndescribe Inner do\nend\nend\n",
            "Spec path should end with `outer/inner*_spec.rb`.",
        ),
        ("spec/é_spec.rb", "describe É do\nend\n", ""),
        (
            "spec/foo_spec.rb",
            "describe Foo do\nend\ndescribe Bar do\nend\n",
            "",
        ),
        (
            "spec/x_spec.rb",
            "describe Foo, type: :routing do\nend\n",
            "",
        ),
        (
            "spec/x_spec.rb",
            "describe Foo, type: :model do\nend\n",
            "Spec path should end with `foo*_spec.rb`.",
        ),
    ];
    assert_messages("rspec_paths.yml", &cases);
}

#[test]
fn acronyms_are_read_from_the_inflections_of_rails() {
    let cases = [
        ("spec/pvp_class_spec.rb", "describe PvPClass do\nend\n", ""),
        (
            "spec/pv_p_class_spec.rb",
            "describe PvPClass do\nend\n",
            "Spec path should end with `pvp_class*_spec.rb`.",
        ),
        ("spec/my_http_spec.rb", "describe MyHTTP do\nend\n", ""),
        (
            "spec/http_server_spec.rb",
            "describe HTTPServer do\nend\n",
            "",
        ),
        ("spec/restful_x_spec.rb", "describe RESTfulX do\nend\n", ""),
        (
            "spec/xml_parser2_spec.rb",
            "describe XMLParser2Go do\nend\n",
            "Spec path should end with `xml_parser2_go*_spec.rb`.",
        ),
        ("spec/foo_bar_spec.rb", "describe FooBar do\nend\n", ""),
    ];
    assert_messages("rspec_inflector.yml", &cases);
}

#[test]
fn a_correction_that_the_plugin_breaks_is_written_in_full() {
    let cases = [
        (
            "every_plugin.yml",
            "HookArgument",
            "before(:each)do\n  é\nend\n",
            "before do\n  é\nend\n",
        ),
        (
            "rspec_options.yml",
            "MetadataStyle",
            "it(\n  'é',\n  :a,\n  :b\n) { c }\n",
            "it(\n  'é',\n  b: true, a: true\n) { c }\n",
        ),
        (
            "rspec_options.yml",
            "MetadataStyle",
            "it('x', :a,) { b }\n",
            "it('x', a: true,) { b }\n",
        ),
    ];
    for (name, cop, text, expected) in cases {
        let outcome = correct(&config(name), cop, text);
        assert_eq!(outcome.output.as_deref(), Some(expected), "{text}");
    }
}

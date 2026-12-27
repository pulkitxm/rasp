use std::path::{Path, PathBuf};
use std::{env, fs, process};

use rasp_ruby::config::{ConfigStore, Environment, Options as ConfigOptions};
use rasp_ruby::cop::Options;
use rasp_ruby::runner::{Outcome, Request, run};

const SETTINGS: &str = "plugins: [rubocop-sorbet]
AllCops: {TargetRubyVersion: 3.1, EnabledByDefault: true}
";
const COMMENTS: &str = "Sorbet: {AutocorrectToRBS: true}
Sorbet/EnforceSignatures: {Style: rbs}
Sorbet/ForbidTStruct: {AutocorrectStyle: rbs}
";
const LOCK: &str = "GEM
  remote: https://rubygems.org/
  specs:
    sorbet-static (0.6.13400-x86_64-linux)
";

struct Project(PathBuf);

impl Project {
    fn new(name: &str, settings: &str) -> Self {
        let folder = env::temp_dir().join(format!("rasp-sorbet-{name}-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(".rubocop.yml"), settings).unwrap();
        Self(folder)
    }

    fn config(&self) -> ConfigStore {
        let options = ConfigOptions {
            config: Some(self.0.join(".rubocop.yml")),
            ..ConfigOptions::default()
        };
        ConfigStore::new(Path::new("."), options, Environment::from_process())
    }

    fn check(&self, file: &str, cop: &str, text: &str) -> Outcome {
        self.check_with(Options::default(), file, cop, text)
    }

    fn check_with(&self, options: Options, file: &str, cop: &str, text: &str) -> Outcome {
        let config = self.config().for_pwd().unwrap();
        let cop = format!("Sorbet/{cop}");
        let request = Request {
            only: &[&cop],
            options: Options {
                autocorrect: true,
                ..options
            },
            ..Request::default()
        };
        run(file, text, &config, request).unwrap()
    }

    fn assert_reported_only(&self, cases: &[(&str, &str)]) {
        for (cop, text) in cases {
            let outcome = self.check("a.rb", cop, text);
            assert_eq!(outcome.offenses.len(), 1, "{cop} {text}");
            assert_eq!(outcome.output, None, "{cop} {text}");
        }
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn corrections_that_would_not_run_are_not_applied() {
    Project::new("run", SETTINGS).assert_reported_only(&[
        ("EnforceSignatures", "class A\n  def a; end\nend\n"),
        (
            "EnforceSignatures",
            "class A\n  extend T::Sig\n\n  class B\n    def a; end\n  end\nend\n",
        ),
        (
            "EnforceSignatures",
            "class A\n  extend T::Sig\n  def a(*); end\nend\n",
        ),
        (
            "EnforceSignatures",
            "class A\n  extend T::Sig\n  def a((b, c)); end\nend\n",
        ),
        (
            "ForbidSigWithoutRuntime",
            "class A\n  T::Sig::WithoutRuntime.sig { void }\n  def a; end\nend\n",
        ),
        (
            "BindingConstantWithoutTypeAlias",
            "A = T.type_alias(a: B)\n",
        ),
        ("BindingConstantWithoutTypeAlias", "A = T.nilable(B).new\n"),
        ("SignatureBuildOrder", "sig { T.params(a: A).override }\n"),
        (
            "CapitalizedTypeParameters",
            "sig { type_parameters(:u, :U).void }\n",
        ),
        ("ForbidTAnyWithNil", "T.any(NilClass, a: B)\n"),
        ("ForbidTAnyWithNil", "T.any(*a, NilClass)\n"),
        (
            "CallbackConditionalsBinding",
            "class A\n  validate :a, if: -> { <<~B }\n    x\n  B\nend\n",
        ),
        (
            "VoidCheckedTests",
            "sig { void().checked(:tests) }\ndef a; end\n",
        ),
    ]);
}

#[test]
fn methods_in_blocks_that_need_the_method_are_not_rewritten() {
    let bodies = [
        "def a\n    yield\n  end",
        "def a\n    super\n  end",
        "def a\n    block_given?\n  end",
        "def a(...)\n    b(...)\n  end",
        "def a(b) = b",
        "private def a\n    b\n  end",
        "def a(b) # why\n    b\n  end",
    ];
    let project = Project::new("block", SETTINGS);
    for body in bodies {
        let text = format!("foo do\n  {body}\nend\n");
        project.assert_reported_only(&[("BlockMethodDefinition", &text)]);
    }
    let captured = "foo do |x|\n  y = 1\n  def a\n    y = 2\n  end\nend\n";
    project.assert_reported_only(&[("BlockMethodDefinition", captured)]);
}

#[test]
fn corrections_that_drop_code_or_a_comment_are_not_applied() {
    Project::new("drop", SETTINGS).assert_reported_only(&[
        ("RedundantExtendTSig", "a; extend T::Sig\n"),
        ("RedundantExtendTSig", "extend T::Sig if a\n"),
        ("RedundantExtendTSig", "a = extend T::Sig\n"),
        ("RedundantExtendTSig", "extend T::Sig # why\n"),
        (
            "ForbidIncludeConstLiteral",
            "class A\n  include(\n    b # why\n  )\nend\n",
        ),
        (
            "ForbidIncludeConstLiteral",
            "class A\n  include(b) { c }\nend\n",
        ),
        (
            "ForbidIncludeConstLiteral",
            "class A\n  include(b do\n    c\n  end)\nend\n",
        ),
        ("ForbidTAnyWithNil", "T.any(\n  A, # why\n  NilClass\n)\n"),
        ("SelectByIsA", "a.select do |b| # why\n  b.is_a?(C)\nend\n"),
        (
            "SetterReturnType",
            "sig { returns(A, # why\n  B) }\ndef a=(b); end\n",
        ),
        (
            "SignatureBuildOrder",
            "sig { params(\n    a: A, # why\n  ).override.void }\n",
        ),
        (
            "EnforceSingleSigil",
            "# typed: true\n=begin\n# typed: true\n=end\n",
        ),
    ]);
}

#[test]
fn a_block_that_tests_another_value_is_not_replaced_by_grep() {
    let text = "b = 1\nx.select { |a| b.is_a?(C) }\n";
    Project::new("grep", SETTINGS).assert_reported_only(&[("SelectByIsA", text)]);
}

#[test]
fn a_sigil_is_not_put_before_the_encoding_of_the_file() {
    let project = Project::new("encoding", SETTINGS);
    for cop in ["TrueSigil", "HasSigil"] {
        project.assert_reported_only(&[(cop, "# encoding: us-ascii\nfoo\n")]);
        let text = "# frozen_string_literal: true\nfoo\n";
        assert!(project.check("a.rb", cop, text).output.is_some());
    }
}

#[test]
fn assertions_are_not_moved_into_a_comment_that_changes_the_code() {
    let settings = format!("{SETTINGS}{COMMENTS}");
    let project = Project::new("assertions", &settings);
    for (cop, name, kind) in [
        ("ForbidTLet", "let", ", B"),
        ("ForbidTCast", "cast", ", B"),
        ("ForbidTMust", "must", ""),
        ("ForbidTUnsafe", "unsafe", ""),
    ] {
        for text in [
            format!("T.{name}(x{kind})\n  .foo\n"),
            format!("y ||\n  T.{name}(x{kind})\n"),
            format!("T.{name}(x || y{kind})\n  .foo\n"),
            format!("a = T.{name}(\n  x{kind} # why\n)\n"),
            format!("foo(<<~A, T.{name}(x{kind}))\n  x\nA\n"),
            format!("a = T.{name}(*x{kind})\n"),
            format!("y *\n  T.{name}(x || z{kind})\n"),
            format!("y..\n  T.{name}(x || z{kind})\n"),
        ] {
            project.assert_reported_only(&[(cop, &text)]);
        }
    }
    project.assert_reported_only(&[
        ("ForbidTBind", "foo(\n  T.bind(self, A)\n)\n"),
        ("ForbidTBind", "T.bind(self, A) # why\n"),
        ("ForbidTBind", "if a\n  T.bind(self, A)\nend\n"),
        (
            "ForbidTCollectionInstantiation",
            "a = T::Array[B # why
].new
",
        ),
        (
            "ForbidTTypeAlias",
            "Foo = T.type_alias { T::Array[a: A] }\n",
        ),
    ]);
}

#[test]
fn a_block_of_an_asserted_value_stays_with_its_call() {
    let project = Project::new("open-block", &format!("{SETTINGS}{COMMENTS}"));
    let text = "pick x,\n  T.must(list.find do |z|\n    z\n  end)\n";
    project.assert_reported_only(&[("ForbidTMust", text)]);
}

#[test]
fn a_signature_stays_in_its_branch() {
    let project = Project::new("branch", SETTINGS);
    let text = "if x\n  sig { void }\nelse\n  def a; end\nend\n";
    project.assert_reported_only(&[("EmptyLineAfterSig", text)]);
}

#[test]
fn a_type_without_an_end_or_with_a_block_in_a_block_is_no_signature() {
    let project = Project::new("types", SETTINGS);
    let deep = format!("#: {}-> A\ndef a=(b); end\n", "-> ^".repeat(300_000));
    let nested = "#: () { () { -> A } -> B } -> C\ndef a=(b); end\n";
    for text in [&deep, nested] {
        let outcome = project.check("a.rb", "SetterReturnType", text);
        assert_eq!(outcome.offenses.len(), 0);
    }
    let block = "#: () { () -> B } -> C\ndef a=(b); end\n";
    let outcome = project.check("a.rb", "SetterReturnType", block);
    assert_eq!(outcome.offenses.len(), 1);
}

#[test]
fn structs_that_a_plain_class_cannot_replace_are_not_rewritten() {
    let settings = format!("{SETTINGS}{COMMENTS}");
    let project = Project::new("structs", &settings);
    for body in [
        "const :a, A, name: 'b'",
        "const :class, A",
        "const :a, A, default: b\n  const :b, B",
        "const :a, A\n  def initialize; end",
        "extend T::Sig\n  const :a, A\n  sig { void }\n  def b; end",
        "foo { const :a, A }",
        "const :a,\n    A # why",
    ] {
        let text = format!("class Foo < T::Struct\n  {body}\nend\n");
        project.assert_reported_only(&[("ForbidTStruct", &text)]);
    }
}

#[test]
fn signatures_that_a_comment_cannot_express_are_kept() {
    let project = Project::new("to-comments", &format!("{SETTINGS}{COMMENTS}"));
    let cases = [
        ("sig { params(b: A).void }", "def a; end"),
        ("sig { params(b: A).void }", "def a(c); end"),
        ("sig { params(b: A).void }", "def a((b, c)); end"),
        ("sig { returns('A') }", "def a; end"),
        ("sig { bind(A).void }", "def a; end"),
        ("sig { foo.void }", "def a; end"),
        ("sig { override }", "def a; end"),
        ("sig { void } # why\nsig { void }", "def a; end"),
        ("sig do\n  # why\n  void\nend", "def a; end"),
        ("sig { params(b: T.any(A, B)).void }", "def a(&b); end"),
        ("sig { void }", "attr_reader :a"),
        ("sig { abstract.returns(A) }", "attr_reader :a"),
    ];
    for (signature, definition) in cases {
        let text = format!("{signature}\n{definition}\n");
        project.assert_reported_only(&[("EnforceSignatures", &text)]);
    }
}

#[test]
fn comments_are_not_translated_to_calls_of_an_undefined_method() {
    let project = Project::new("to-calls", SETTINGS);
    project.assert_reported_only(&[("EnforceSignatures", "#: -> void\ndef a; end\n")]);
}

#[test]
fn the_locked_version_decides_what_is_checked() {
    let project = Project::new("locked", SETTINGS);
    let text = "def a\n  @a = T.let(@a, T.nilable(B))\n  @a ||= b\nend\n";
    let wrong = "def a\n  @a = T.let(nil, T.nilable(B))\n  @a ||= b\nend\n";
    let commented = "def a\n  @a = T.let(@a, T.nilable(B)) # why\n  @a ||= b\nend\n";
    let old = "ObsoleteStrictMemoization";
    let buggy = "BuggyObsoleteStrictMemoization";
    assert!(project.check("a.rb", old, text).offenses.is_empty());
    assert!(project.check("a.rb", buggy, wrong).offenses.is_empty());
    fs::write(project.0.join("Gemfile.lock"), LOCK).unwrap();
    assert_eq!(
        project.check("a.rb", old, text).output.as_deref(),
        Some("def a\n  @a ||= T.let(b, T.nilable(B))\nend\n")
    );
    let keep_code = Options {
        keep_code: true,
        ..Options::default()
    };
    let kept = project.check_with(keep_code, "a.rb", old, text);
    assert_eq!((kept.offenses.len(), kept.output), (1, None));
    let kept = project.check_with(keep_code, "a.rb", buggy, wrong);
    assert_eq!((kept.offenses.len(), kept.output), (1, None));
    assert_eq!(
        project.check("a.rb", buggy, wrong).output.as_deref(),
        Some("def a\n  @a = T.let(@a, T.nilable(B))\n  @a ||= b\nend\n")
    );
    project.assert_reported_only(&[
        (old, commented),
        (
            old,
            "def a\n  @a = T.let(@a, T.nilable(B))\n  @a ||= b rescue c\nend\n",
        ),
        ("RedundantTLet", "A = T.let(B.new, # why\n  B)\n"),
    ]);
}

#[test]
fn interface_files_belong_in_the_allowed_folders() {
    let project = Project::new("interfaces", SETTINGS);
    let cop = "ForbidRBIOutsideOfAllowedPaths";
    let count = |path: &str| project.check(path, cop, "class A; end\n").offenses.len();
    assert_eq!(count("lib/a.rbi"), 1);
    assert_eq!(count("sorbet/rbi/a.rbi"), 0);
    assert_eq!(count("rbi/a.rbi"), 0);
    assert_eq!(count("lib/a.rb"), 0);
    let cop = "SingleLineRbiClassModuleDefinitions";
    let outcome = project.check("rbi/a.rbi", cop, "class A\n  # why\nend\n");
    assert_eq!((outcome.offenses.len(), outcome.output), (1, None));
}

#[test]
fn names_that_the_plugin_no_longer_knows_stop_the_run() {
    let old = "Sorbet/OneAncestorPerLine: {Enabled: true}
Sorbet/EnforceSignatures: {AllowRBS: true}
";
    let project = Project::new("obsolete", &format!("{SETTINGS}{old}"));
    let store = project.config();
    let message = store.for_pwd().err().unwrap().to_string();
    for part in [
        "The `Sorbet/OneAncestorPerLine` cop has been removed since \
         `require_ancestor` now takes a block instead of arguments.",
        "obsolete parameter `AllowRBS` (for `Sorbet/EnforceSignatures`) found in ",
        "`AllowRBS` has been renamed to `Style`.",
    ] {
        assert!(message.contains(part), "{message}");
    }
}

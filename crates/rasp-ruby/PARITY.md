# Parity with RuboCop

The reference is RuboCop 1.93.0 with rubocop-ast 1.54.0 and parser 3.3.14.0, as pinned in
`.github/actions/parity-tools/action.yml`.

Last update: 2026-12-23, 00:10 UTC. The table is from 2026-12-22, 12:20 UTC.

## State

All 613 cops of RuboCop are ported and wired into `rasp fmt`, `rasp lint` and `rasp lint --fix`. RuboCop
is only used for what is listed under the known gaps. Every file is identical, except where RuboCop breaks the code.

| Part                                         | Files compared | Identical | Different |
| -------------------------------------------- | -------------- | --------- | --------- |
| `--fix-layout` output, whole projects        | 11526          | 11523     | 3         |
| Offenses of all cops, whole projects         | 11526          | 11526     | 0         |
| `--autocorrect` output and offenses          | 11526          | 11522     | 4         |
| A second `--fix-layout` run on the result    | 11526          | 11526     | 0         |
| A second `--autocorrect` run on the result   | 11525          | 11525     | 0         |
| Redundant directives in made-up files, below | 885            | 868       | 17        |

The projects are compared with the configuration, options and versions that they really use. RuboCop
reports 196848 offenses, and with `--autocorrect` it reports 359350. The offenses are compared by cop, line and
column, and the corrected files byte by byte. 56 offenses of the plugins rubocop-minitest and
rubocop-rspec are not compared, and neither is the text of the 14 files that they correct.

The 3 files that differ in the first row, the same 3 and 1 more in the third row, and the 17 of the last
row are bugs of RuboCop, see the causes below.

Other checks:

- The 52 cops of rubocop-performance 1.27.0, each alone, on 40930 files of the source archives below and
  with 2 sets of options, Ruby 3.1 and 3.4: 12193 results with offenses, 29040 lines of offenses and
  corrections. 2 files differ, because the plugin stops with an error on them: `EncodingError` in
  `Performance/StringIdentifierArgument` and `ClobberingError` in `Performance/DeletePrefix`. This compares
  the corrections of the plugin. `rasp lint --fix` leaves some of them out, as DIVERGENCES.md says.
- The 116 cops of rubocop-rspec 3.11.0, each alone, on the 10762 spec files of the same archives. 3 sets of
  options for all cops and 1 more for 5 of them, Ruby 3.1 and 3.4: 156934 results with 1016344 offenses and
  62965 corrected files. 140 differ: 134 corrections that rasp-ruby leaves out, 2 that it repairs, see below, and 4
  where the plugin stops with a `ClobberingError` in `RSpec/ReturnFromStub`. No corrected file fails to parse
  or changes in a second run.
- All cops of RuboCop and rubocop-rspec at once with their defaults, on every eighth of these files: 85204
  offenses, 30963 of them of the plugin, all identical. With the corrections of all RSpec cops at once 1316 of
  1321 files are identical, and the other 5 hold the corrections named below.
- The 5 cops of rubocop-rake 0.7.1, each alone, for Ruby 3.1 and 3.4, on the 1553 of these 40930 files that
  hold the word `task` or `namespace`, and for Ruby 3.1 on 395 more Rakefiles and `.rake` files from the
  archives and the gems: 5240 lines, all identical.
- The 55 cops of rubocop-minitest 0.41.0, each alone, on the 13120 of these 40930 files that lie in a test
  folder or hold a word such as `assert`, `refute`, `must_` or `focus`, and on every eighth other file, with
  3 sets of options for Ruby 3.1 and 3.4: 255135 offenses, all identical. In 1 file the plugin stops with an
  error, `NoMethodError` in `Minitest/AssertSame`. In 214 files rasp-ruby leaves out corrections that change
  code, see the table below, 168 of them for `proc { ... }.must_raise` in `Minitest/GlobalExpectations`.
- The 63 cops of rubocop-sorbet 0.17.2, each alone, on 6816 files with 3 sets of options for Ruby 3.1 and
  3.4: 718038 offenses, all identical apart from 44 results where the plugin stops with an error
  (`NoMethodError`, `ClobberingError` and `RBI::RBSPrinter::Error`). In 2780 files rasp-ruby leaves out
  corrections, 2706 of them for `Sorbet/EnforceSignatures`, see below.
- 8 cops with the options of rubocop-rails-omakase 1.1.0 that differ from the defaults, on every fourth
  of these files: 180925 lines, all identical.
- `rasp lint --fix` with all cops of rubocop-minitest, rubocop-rake, rubocop-rspec, rubocop-sorbet and
  rubocop-shopify at once on 10021 of these files: 8783 files changed, each still valid for Prism and with
  all its comments apart from the `# typed:` lines, and none changed by a second run.
- The configuration of rubocop-shopify 3.1.0 with its 2 cops, on every sixth file of 264 projects, 7124 files:
  161733 offenses. 225 are missing and 10 extra: 179 of these 235 are syntax errors in files with more than
  one, 54 are in a `vendor` folder, which rasp skips, and 2 are one message with a shorter path.
- The settings of all cops that a `.standard.yml` leads to, in 28 made-up projects with the options of
  standard 1.57.0, against the code of the gem on RuboCop 1.93.0: all identical.
- The finished `rasp lint`, `rasp fmt` and `rasp lint --fix`, run on copies of the 39 projects, give the
  same result as RuboCop in every file that rasp takes for Ruby, apart from the files named above.
- `rasp lint` against RuboCop on 140 more projects with 24672 files, from the source archives of Ubuntu
  24.04: 514342 offenses with their messages. 2497 are missing: 2488 behind links to other files or
  folders, 8 in a project whose configuration comes from a page that was not there, and 1 syntax error with
  another text. 81 are extra: 80 in that project and the other text.
- `rasp fmt` on 264 projects from the same place: 8161 files changed, each with the same Prism syntax tree as before when
  strings are compared by value, and none changed by a second run.
- `python3 scripts/ruby-behavior.py target/debug/rasp --seed 1` writes 4000 Ruby programs with
  conditions, loops, rescues and blocks. It corrects half of them with the default configuration and
  `NewCops: enable`, and the others with 20 random selections of cops. Then it runs both versions with 24
  sets of values. With the seeds 1 to 24, 76025 programs are corrected, and all of them still do the
  same. Without the changes that DIVERGENCES.md lists, 432 of 3370 programs of seed 1 do not.
  These runs held no match with `=~`, which the script wrote wrongly then. With it, 5502 programs are
  corrected with the seeds 25 to 28 (`--programs 1500`), and all of them still do the same.
- `rasp lint --fix` on 263 of these projects: 9949 files changed, each still valid for Prism, and none
  changed by a second run. The run on google-api-client passed the limit of 100 s and was not compared.
- 929 snippets with the recorded offenses and corrections of 584 cops are part of the tests of this crate.
  `tests/ruby_parity.rs` runs the same snippets through RuboCop and rasp, with all cops at once: all
  offenses are identical, and so are the results of `--fix-layout` and `--autocorrect`. rasp refuses the
  layout corrections of a few snippets, because they reorder methods or change a string continuation
  (`Layout/ClassStructure`, `Layout/RedundantLineBreak`), so the code means something else.
  It also leaves 3 files alone that hold nothing but an empty comment, because rasp never empties a file.
- Each cop alone, with 8 sets of options, on the snippets of RuboCop's own test suite and on real
  files: 363697 results identical, 22 different. The 22 are corrections that break the code, see below.
  154 results of `Lint/ScriptPermission` are not usable, because the reference run changed the mode of
  the files that the next run read.
- The resolved configuration of all 306 projects in the test data that have a `.rubocop.yml`: all
  identical, 103597 cop configurations. This covers `inherit_from`, `inherit_gem`, `inherit_mode`
  and nested directories.
- Syntax tree, node locations and tokens of 736 snippets for each of 12 Ruby versions from 2.0 to
  4.0: all 8832 identical. Two more snippets with a null byte, in `%W[]` and in `<<~`, differ before
  Ruby 3.3 and are left out of the test.
- Ranges and messages of all syntax errors of a file, on the files of the test data that Ruby 2.7
  rejects and that can be decoded: 516 of 529 lists identical, 528 have the same first error.
- For Ruby 3.3 and later another parser reports the syntax errors, and only the first error of a file
  is made like its first error. On the 174 files that Ruby 3.4 rejects: 158 have the same position
  and message, 2 more the same position. On 838 files with one random change: 717 and 44. The later
  errors of a file differ in most cases.
- The check for redundant `rubocop:disable` and `rubocop:enable` comments with its extra inspection
  loop: 885 files with real, tested or random directives, with the Layout cops switched on. In 10 of
  the identical files the message suggests another cop name of the same similarity (`did you mean`).
- 16000 lines with four offenses each are corrected in 1.8 s, 64000 lines in 11 s.
- The variable analysis that the Lint cops need: 1928 files, all identical.

## Test data

39 projects with their own configuration files, from the source archives of Ubuntu at fixed
versions, so a version is a release and not a commit:

| Project   | Version | Files | Project     | Version | Files | Project          | Version | Files |
| --------- | ------- | ----- | ----------- | ------- | ----- | ---------------- | ------- | ----- |
| rails     | 7.2.3   | 3236  | rubygems    | 3.6.7   | 796   | graphql          | 2.5.19  | 692   |
| nanoc     | 4.14.6  | 672   | sequel      | 5.101.0 | 621   | rspec            | 3.13.0  | 577   |
| rouge     | 4.7.0   | 533   | faker       | 2.21.0  | 527   | shoulda-matchers | 7.0.1   | 282   |
| pry       | 0.15.2  | 229   | mail        | 2.8.1   | 205   | nokogiri         | 1.18.10 | 202   |
| prawn     | 2.5.0   | 201   | puma        | 6.6.0   | 196   | byebug           | 13.0.0  | 194   |
| gitlab    | 6.1.0   | 170   | octokit     | 10.0.0  | 167   | rspec-rails      | 8.0.3   | 158   |
| jekyll    | 4.4.1   | 142   | redis       | 5.4.1   | 137   | liquid           | 5.4.0   | 136   |
| sprockets | 4.2.1   | 131   | simplecov   | 0.22.0  | 110   | capistrano       | 3.20.0  | 108   |
| rack      | 3.2.4   | 105   | asciidoctor | 2.0.26  | 102   | rake             | 13.3.1  | 96    |
| i18n      | 1.14.8  | 93    | oj          | 3.16.15 | 89    | devise           | 4.9.3   | 83    |
| thor      | 1.5.0   | 78    | faraday     | 2.14.1  | 75    | dalli            | 3.2.8   | 73    |
| listen    | 3.10.0  | 68    | webpacker   | 5.4.3   | 62    | jwt              | 2.7.1   | 62    |
| sidekiq   | 7.3.2   | 57    | bootsnap    | 1.18.3  | 47    | sinatra          | 4.2.1   | 14    |

Both sides ran with `--ignore-unrecognized-cops`, because the cops of plugins were not supported at that time.

## Causes of the differences

RuboCop's result means something else than the input here, or is not valid. rasp-ruby reports the same
offenses but does not apply these corrections.

- 1 file with `--autocorrect`, `spec/extensions/json_serializer_spec.rb` of sequel: RuboCop leaves code
  that the Ruby version of the project, 2.0, cannot parse, and stops halfway through its corrections. rasp-ruby leaves the file as it was.
  `Style/BlockDelimiters` makes `f [a.b({}) do |x| ... end]` from braces, which is an error before Ruby
  2.4, and RuboCop then reports the syntax error in its own result.

- 1 file with `--fix-layout` and `--autocorrect`, `test/manpage_test.rb` of asciidoctor: `Layout/HeredocIndentation` changes the text of a
  `<<~` here-document that mixes spaces and tabs. This program prints `"a\n\tb\n"` before and
  `"     a\nb\n"` after `rubocop -x`, where `\t` stands for a tab:

  ```text
  x = <<~EOS
        a
  \tb
  \tEOS
  puts x.inspect
  ```

- 2 files of sequel with `--fix-layout` and `--autocorrect`, `spec/extensions/provenance_spec.rb` and
  `spec/extensions/unused_associations_spec.rb`: `Layout/TrailingWhitespace` removes spaces inside a
  multi-line regular expression and inside a here-document. In the first file a line ends in a
  backslash and a space, so removing the space also joins two lines of the expression. RuboCop
  documents this for here-documents with the option `AllowInHeredoc`.

`x { f(it:) }` crashes RuboCop with its default parser, so it reports a syntax error in valid Ruby 3.4.
rasp-ruby reads it as RuboCop does with `ParserEngine: parser_prism`.

`rasp lint --fix` holds back more corrections, because they change what a program does. They are listed in
[DIVERGENCES.md](../../DIVERGENCES.md). The comparisons above ran without this rule.

`Lint/RedundantCopEnableDirective` removes a `rubocop:pop` without a `push` together with the line
break after it, so `a # rubocop:pop` followed by the line `b` becomes `a b`. rasp-ruby keeps the line
break. This is the cause of all 17 differences in the redundant directives, which are random test
files. No file of the 39 projects has this.

Some corrections that RuboCop calls safe, or that `--autocorrect-all` applies, break the code. rasp-ruby
reports the same offense there but does not apply the correction. `tests/safety.rs` has a case for each:

| Cop                                   | Before                                      | RuboCop writes                       |
| ------------------------------------- | ------------------------------------------- | ------------------------------------ |
| `Style/RedundantRegexpCharacterClass` | `/[a] +/x`                                  | `/a]+/x`                             |
| `Style/RedundantRegexpCharacterClass` | `/\u{61 62}+[a]abcdef/`                     | `/\u{61 62}+[a]f`                    |
| `Style/RedundantRegexpEscape`         | `/\u{61 62}+\:abcdef/`                      | `/\u{61 62}+\:aef/`                  |
| `Style/RedundantRegexpArgument`       | `split(/"\n/)`                              | `split('"\n')`                       |
| `Style/RedundantRegexpConstructor`    | `foo if Regexp.new(/a/)`                    | `foo if /a/`                         |
| `Style/RedundantSelfAssignmentBranch` | `x = if foo then x else return end`         | `x = return unless foo`              |
| `Style/RedundantStringEscape`         | `"\\#\{x}"`                                 | `"\\#{x}"`                           |
| `Style/RedundantStructKeywordInit`    | `Struct.new(:a, **x, keyword_init: true)`   | `Struct.new(:a)`                     |
| `Style/SelectByKind`                  | <code>select { \|y\| y.is_a?(y.z) }</code>  | `grep(y.z)`                          |
| `Style/SendWithLiteralMethodName`     | `foo.public_send :bar, {a: 1}`              | `foo.bar {a: 1}`                     |
| `Style/SingleLineBlockParams`         | <code>\|a, b\| a += b</code>                | <code>\|acc, elem\| a += elem</code> |
| `Style/SingleLineDoEndBlock`          | `foo do bar(<<~A) end.baz`                  | `.baz` inside the block              |
| `Style/StaticClass`                   | a class that calls its own `new`            | a module                             |
| `Style/SuperArguments`                | `super(bar, &:baz)` with a parameter `&baz` | `super`                              |
| `Style/SwapValues`                    | a swap whose `tmp` is read later            | `tmp` is no longer set               |
| `Style/YodaExpression`                | `2.*(x + y)`                                | `x + y.*(2)`                         |

The same holds for corrections of rubocop-rspec 3.11.0. `tests/rspec.rs` has a case for each:

| Cop                               | Before                                             | The plugin writes                           |
| --------------------------------- | -------------------------------------------------- | ------------------------------------------- |
| `RSpec/ChangeByZero`              | `expect { a }.not_to change { A.b }.by(0)`         | the same without `.by(0)`                   |
| `RSpec/DescribedClass`            | `foo.described_class`                              | `Foo`                                       |
| `RSpec/EmptyExampleGroup`         | `RSpec.describe('x') { }.run`                      | an empty file                               |
| `RSpec/Eq`                        | `be == { a: 1 }`                                   | `eq { a: 1 }`                               |
| `RSpec/Eq`                        | `be ==` with its value on the next line            | `eq` without a value                        |
| `RSpec/ExampleWording`            | `"should #{x ? 'a' : 'b'}"`                        | `"#{xes ? 'a' : 'b'}"`                      |
| `RSpec/ExcessiveDocstringSpacing` | `"does #{x  +  1} "`                               | spaces inside the code removed              |
| `RSpec/ExpectChange`              | `change(a + b, :c)`                                | `change { a + b.c }`                        |
| `RSpec/ImplicitExpect`            | `should == 1`                                      | `is_expected.to == 1`, which checks nothing |
| `RSpec/LeadingSubject`            | a `subject` below `if`                             | the `subject` outside of the condition      |
| `RSpec/MetadataStyle`             | `:"a-b"`                                           | `a-b: true`                                 |
| `RSpec/Output`                    | <code>foo \|\| puts('x')</code>                    | <code>foo \|\|</code>                       |
| `RSpec/PredicateMatcher`          | `expect(a + b).to be_c`                            | `expect(a + b.c?).to be(true)`              |
| `RSpec/PredicateMatcher`          | a heredoc in an `expect` that spans several lines  | the heredoc away from its text              |
| `RSpec/PredicateMatcher`          | `expect(a.b? 1).to be_truthy, 'c'`                 | `expect(a).to be_b 1, 'c'`                  |
| `RSpec/ReceiveNever`              | `not_to receive(:a).never`                         | `not_to receive(:a)`                        |
| `RSpec/ReceiveMessages`           | `allow(a).to receive(:b).and_return(1); c`         | the line without `c`                        |
| `RSpec/ReturnFromStub`            | `allow(a).to(receive(:b)) { 1 }`                   | `allow(a).to(receive(:b)).and_return(1)`    |
| `RSpec/ReturnFromStub`            | a block with two values                            | `and_return(1` and the other value          |
| `RSpec/ReturnFromStub`            | <code>receive(:a) { \|b\| c }.and_return(1)</code> | a second block, <code>{ 1 }</code>          |
| `RSpec/ScatteredSetup`            | hooks with parameters, or one of them below `if`   | one hook with names that it does not have   |
| `RSpec/SortMetadata`              | `b: 1, **c, a: 2`                                  | `a: 2, b: 1`                                |
| `RSpec/VerifiedDoubleReference`   | `instance_double('resource')`                      | `instance_double(resource)`                 |
| `RSpec/Yield`                     | <code>to(receive(:a)) { \|&b\| b.call }</code>     | `to(receive(:a)).and_yield`                 |

A correction of rubocop-rspec that moves or removes whole lines is not applied when these lines hold other
code, and neither is one that removes a call whose value is used. Where the plugin stops with an error, rasp-ruby
reports the finding. For `before(:each)do` the plugin writes `beforedo`, and `RSpec/MetadataStyle` puts a
comma at the start of a line or after another comma. rasp-ruby writes `before do` and `:a` as `a: true` in place.

RuboCop checks a correction of the cops for parentheses and line breaks in the method, class or module alone
that the code stands in. rasp-ruby also looks at the code around it, and reports nothing where the correction
would change that:

- A call in the header of a class, a module or `def x.y` that would become a local variable. With `x = 1` above,
  RuboCop turns `class Foo < x()` into `class Foo < x`, which reads the variable.
- Code that follows a method without an `end`. In `def c = (a # why`, next line `) if z`, RuboCop removes the
  parentheses and leaves `if z` alone on its line, which Ruby cannot read.

As in RuboCop, a correction in a method, class or module of more than 64 KB is not checked in this way.

A file that is not UTF-8 is checked but never written. RuboCop encodes the characters of an ISO-8859-1
file twice.

12 more files have a syntax error for the Ruby version of their project. RuboCop leaves them alone
too, 6 of them are templates.

The same holds for these corrections of rubocop-minitest. `tests/minitest_safety.rs` has a case for each:

| Cop                                 | Before                                            | rubocop-minitest writes                          |
| ----------------------------------- | ------------------------------------------------- | ------------------------------------------------ |
| any that replaces an assertion      | `assert(a&.empty?)`                               | `assert_empty(a)`                                |
| any that replaces an assertion      | `assert(a # why`, next line `.include?(b))`       | `assert_includes(a, b)`                          |
| any that replaces an assertion      | `assert_equal nil, { a: 1 }`                      | `assert_nil { a: 1 }`, a block                   |
| `Minitest/AssertEmptyLiteral`       | `assert_equal({ **a }, b)`                        | `assert_empty(b)`                                |
| `Minitest/AssertEqual`              | `assert a == nil`                                 | `assert_equal a, nil`, which Minitest 6 bans     |
| `Minitest/AssertInDelta`            | `refute_equal 1.0, nil`                           | `refute_in_delta(1.0, nil)`, an error            |
| `Minitest/AssertIncludes`           | `assert(a.include?(b.c d))`                       | `assert_includes(a, b.c d)`                      |
| `Minitest/AssertMatch`              | `assert a =~ b`                                   | `assert_match a, b`, with `b` as the pattern     |
| `Minitest/AssertMatch`              | `assert a =~ /(b)/` before a line that reads `$1` | `assert_match /(b)/, a`, which leaves `$1` alone |
| `Minitest/AssertOperator`           | `assert(a[:b] = 1)`                               | `assert_operator(a, :[]=, :b)`                   |
| `Minitest/AssertPathExists`         | `assert Foo::File.exist?(a)`                      | `assert_path_exists a`                           |
| `Minitest/AssertPredicate`          | `assert block_given?`                             | `assert_predicate self, :block_given?`           |
| `Minitest/AssertRespondTo`          | `assert(a.respond_to?(:b, true))`                 | `assert_respond_to(a, :b)`                       |
| `Minitest/Focus`                    | `foo(focus)`                                      | nothing, the line is gone                        |
| `Minitest/GlobalExpectations`       | `proc { a }.must_raise B`                         | `_ { proc { a } }`, which never calls `a`        |
| `Minitest/GlobalExpectations`       | `->(x) { a }.must_raise B`                        | `_ { a }.must_raise B`                           |
| `Minitest/LifecycleHooksOrder`      | a `private` between the two methods               | the hook above `private`                         |
| `Minitest/LiteralAsActualArgument`  | `assert_equal(*a, 1)`                             | `assert_equal(1, *a)`                            |
| `Minitest/RedundantMessageArgument` | `assert_equal(a, nil, nil)`                       | `assert_equal(a)`                                |
| `Minitest/ReturnInTestMethod`       | `return b`                                        | `skip`, without `b`                              |
| `Minitest/TestMethodName`           | `def a` that another method calls                 | `def test_a`, and the call fails                 |

The same holds for these corrections of rubocop-sorbet. `tests/sorbet_safety.rs` has a case for each:

| Cop                                 | Before                                          | rubocop-sorbet writes                             |
| ----------------------------------- | ----------------------------------------------- | ------------------------------------------------- |
| any that drops part of the code     | a comment in that part                          | the code without the comment                      |
| any that adds a sigil               | `# encoding: us-ascii`                          | the sigil above it, and Ruby ignores the encoding |
| any that writes a type as a comment | `T.must(x)`, next line `.foo`                   | `x #: as !nil`, next line `.foo`                  |
| any that writes a type as a comment | `T.cast(x \|\| y, B)`, next line `.foo`         | `x \|\| y #: as B`, next line `.foo`              |
| `Sorbet/BlockMethodDefinition`      | `def a` with `yield`, `super` or `block_given?` | `define_method(:a) do`, where they fail           |
| `Sorbet/BlockMethodDefinition`      | `y = 1`, next line `def a`, next line `y = 2`   | `define_method`, which sets the outer `y`         |
| `Sorbet/EnforceSignatures`          | `def a(b)` in a class without `extend T::Sig`   | `sig { ... }`, which is not defined               |
| `Sorbet/EnforceSignatures`          | `#: (A) -> B`                                   | `sig { ... }`, not defined in most such files     |
| `Sorbet/EnforceSignatures`          | `sig { params(b: T.any(A, B)).void }` for `&b`  | `#: { (A \| B) } -> void`, not valid RBS          |
| `Sorbet/EnforceSignatures`          | `sig { bind(A).void }`                          | `#: -> void`, without `A`                         |
| `Sorbet/EnforceSingleSigil`         | `=begin` above a second sigil                   | `begin`                                           |
| `Sorbet/ForbidIncludeConstLiteral`  | `include(b do ... end)`                         | `T.unsafe(self).include b do`, for `include`      |
| `Sorbet/ForbidSigWithoutRuntime`    | a class without `extend T::Sig`                 | `sig { ... }`, which is not defined               |
| `Sorbet/ForbidTBind`                | `foo(`, next line `T.bind(self, A)`             | `foo(` with a comment as its argument             |
| `Sorbet/ForbidTStruct`              | `const :a, A, name: 'b'`                        | `attr_reader :a`, without the name                |
| `Sorbet/ForbidTStruct`              | `const :class, A`                               | `@class = class`, a syntax error                  |
| `Sorbet/RedundantExtendTSig`        | `a; extend T::Sig`                              | nothing, `a` is gone too                          |
| `Sorbet/SelectByIsA`                | <code>x.select { \|a\| b.is_a?(C) }</code>      | `x.grep(C)`                                       |

`Sorbet/EnforceSignatures` turns `sig` blocks into RBS comments, but not RBS comments into `sig` blocks. Of 14745
such comments in the compared files, 18 are in a file that has `extend T::Sig`.

`Sorbet/SingleLineRbiClassModuleDefinitions` puts the `;` into the superclass of
`class A < B.new(` when its arguments start on the next line, which does not parse. rasp-ruby puts it before the `end`.

## Known gaps

For the cops of plugins, the project index, ERB, remote configurations, another locked version and
options that change results, rasp runs an installed RuboCop when there is one that fits. Without one
it follows the rest of the configuration, names what it did not follow, does not rewrite the files
and exits 2, unless `allow_unfollowed_settings = true` under `[ruby]` in `rasp.toml` accepts that.

- Cops of plugins such as rubocop-rails or standard-rails, except rubocop-minitest, rubocop-performance, rubocop-rake, rubocop-rspec, rubocop-shopify, rubocop-sorbet and standard-custom. The settings that these plugins change for RuboCop's own cops are followed.
- `.rbi` files, also when `Include` names them. `rasp lint` does not read them, so `Sorbet/ForbidExtendTSigHelpersInShims`, `Sorbet/ForbidRBIOutsideOfAllowedPaths` and `Sorbet/SingleLineRbiClassModuleDefinitions` report nothing there.
- A plugin with `enabled: false` in a `.standard.yml` is switched off, also standard-base, standard-custom and standard-performance, with which standard 1.57.0 stops with an error.
- `fix`, `format` and `parallel` in a `.standard.yml`, which are options of the command `standardrb`.
- The project index (`AllCops/UseProjectIndex`, off by default).
- ERB in a `.rubocop.yml` that does more than read settings, and a remote configuration that is not in the cache.
- A `Gemfile.lock` with another version of a built-in plugin, or of RuboCop when there is a
  configuration or the lockfile lists rubocop under its dependencies.
- The options of the file `.rubocop` and of the variable `RUBOCOP_OPTS` that change results, such as
  `--only` or `--config`. Options that only change what RuboCop prints are ignored.
  rasp never passes on options that would make RuboCop write files or leave out findings, nor
  `--only` and `--lint` to `rasp fmt`.
- `AllCops: RubyInterpreters`. A file without an extension is a Ruby script when the name of a command
  in its first line contains `ruby` or `rake`. RuboCop looks for these names anywhere in the line, and
  so takes `#!/opt/ruby/bin/python3` for Ruby.
- A linked folder, and in `rasp fmt` a linked file, that leads out of the folders rasp checks. RuboCop
  follows the link. rasp names it in a warning.
- A file with syntax errors whose target version is Ruby 3.3 or later: RuboCop uses another parser there.
  The first error is the same in 158 of 174 files, the later ones mostly differ. The file is reported and
  left alone in the same way.
- Code that is nested more than 12000 levels deep is left as it is, with a message.
- Regular expressions that Ruby rejects and rasp-ruby accepts: a look-behind of variable length, a
  group that calls itself without end, and an escape that starts a range backwards (`[b-\u{41}]`).
- `rasp fmt` and `rasp lint` do not check the files whose configuration inherits from a gem that is not
  installed, and exit 2.
- `RSpec/SpecFilePathFormat` with `EnforcedInflector: active_support` reads the `acronym` lines of the inflections
  file. It does not run the file, so other rules in it have no effect. A missing file switches the cop off.
- Source files with non-ASCII characters in a rare encoding such as CP437 or ISO-2022-JP: RuboCop
  converts them, rasp-ruby reports an unsupported encoding.

## Speed and size

Same files, one thread, without cache, processor time on a busy machine:

| Project | Files | RuboCop | rasp-ruby | RuboCop `--autocorrect` | rasp-ruby |
| ------- | ----- | ------- | --------- | ----------------------- | --------- |
| puma    | 196   | 4.4 s   | 0.28 s    | 4.4 s                   | 0.32 s    |
| gitlab  | 170   | 11.2 s  | 0.62 s    | 12.7 s                  | 0.61 s    |
| rack    | 105   | 4.7 s   | 0.28 s    | 7.1 s                   | 0.41 s    |

This is a build with optimisation level 2, not the release profile. A program with only this crate and
its dependencies has 10.6 MB without symbols. rasp has some of the dependencies already: at the same
level and without symbols it grows by 7679 KB, from 124188 to 131867 KB. The release profile was not measured.

Made-up files with one cop at a time, seconds with one thread, on a busy machine:

| Repeated code                    | Cop                                      | 1000 | 10000 | 100000 |
| -------------------------------- | ---------------------------------------- | ---- | ----- | ------ |
| `foo()` after `foo = 1`          | `Style/MethodCallWithoutArgsParentheses` | 0.04 | 0.26  | 0.54   |
| `def a1() = b()`                 | `Style/MethodCallWithoutArgsParentheses` | 0.03 | 0.17  | 1.67   |
| `a(<<~X)` with a tab             | `Layout/HeredocIndentation`              | 0.06 | 0.38  | 4.79   |
| `a(b,` and `i)` on the next line | `Layout/RedundantLineBreak`              | 0.10 | 0.36  | 3.66   |
| `if`, `else` that assign `b`     | `Style/ConditionalAssignment`            | 0.07 | 0.64  | 6.69   |
| `a \` and `.b` on the next line  | `Style/RedundantLineContinuation`        | 0.02 | 0.11  | 0.88   |

Still slower than linear: 10000 unused variables in one method (1.4 s), and thousands of findings of
`Layout/HeredocIndentation`, `Layout/RedundantLineBreak`, `Style/SendWithLiteralMethodName` or
`Style/ConditionalAssignment` inside one array, hash or statement, or in a method that reads `__LINE__`.

## Next

Cops of other plugins than rubocop-minitest, rubocop-performance, rubocop-rake, rubocop-rspec, rubocop-shopify and rubocop-sorbet.

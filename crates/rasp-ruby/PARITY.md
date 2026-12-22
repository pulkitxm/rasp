# Parity with RuboCop

The reference is RuboCop 1.93.0 with rubocop-ast 1.54.0 and parser 3.3.14.0, as pinned in
`.github/actions/parity-tools/action.yml`.

Last update: 2026-12-22, 09:20 UTC.

## State

| Part                                      | Files compared | Identical | Different |
| ----------------------------------------- | -------------- | --------- | --------- |
| `--fix-layout` output, whole projects     | 11526          | 11523     | 3         |
| Layout offenses, whole projects           | 11526          | 11526     | 0         |
| A second run on the result                | 11526          | 11526     | 0         |
| Offenses of the ported cops               | 11526          | 11526     | 0         |
| `--autocorrect` output of the ported cops | 10905          | 10905     | 0         |
| Redundant directives, see below           | 885            | 868       | 17        |

579 cops are ported: all of Layout, Metrics, Naming, Security, Bundler, Gemspec and Migration, all of
Lint except `Lint/Syntax`, and Style except the last 32 cops. Nothing is wired into rasp's commands.

The rows for the ported cops were measured with these 579 cops and with the configuration, options and
versions that the projects really use: 196776 offenses with the same cop, line and column. 128
more offenses are not compared: 57 of 5 cops that are not ported, 15 of `Lint/RedundantCopDisableDirective`,
which depends on all other cops, and 56 of the plugins rubocop-minitest and rubocop-rspec.

The row for `--autocorrect` covers the projects whose reference run is finished. 30 of its files are
not compared, because a cop that is not ported corrects them.

RuboCop changes 1227 of the 11526 files and corrects 129352 of 133597 offenses. The offenses are
compared by cop, line, column and whether they were corrected.

Other checks:

- Each cop alone, with 8 sets of options, on the snippets of RuboCop's own test suite and on real
  files: 121993 results for Layout, all identical, and 267 other cops with 133741 identical and 6
  different results. The cause of the 6, the escapes for control characters, is corrected since then.
- The resolved configuration of all 306 projects in the test data that have a `.rubocop.yml`: all
  identical, 103597 cop configurations. This covers `inherit_from`, `inherit_gem`, `inherit_mode`
  and nested directories.
- Syntax tree, node locations and tokens of 736 snippets for each of 12 Ruby versions from 2.0 to
  4.0: all 8832 identical. Two more snippets with a null byte, in `%W[]` and in `<<~`, differ before
  Ruby 3.3 and are left out of the test.
- Range and message of the first syntax error, on the 531 files of the test data that Ruby 2.7
  rejects and that can be decoded: 524 identical. RuboCop lists every error that its parser finds
  after the first one, rasp-ruby only the first. The messages for Ruby 3.3 and later are those of
  another parser and differ in most files.
- The check for redundant `rubocop:disable` and `rubocop:enable` comments with its extra inspection
  loop: 885 files with real, tested or random directives, with the Layout cops switched on. 440 more
  files switch on cops that are not ported yet and are not counted. In 10 of the identical files the
  message suggests another cop name of the same similarity (`did you mean`).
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

Both sides ran with `--ignore-unrecognized-cops`, because cops of plugins are not supported.

## Causes of the differences

The 3 files of the first row are left as they were, because RuboCop's result means something else than the input.
The edits themselves are identical.

- 1 file, `test/manpage_test.rb` of asciidoctor: `Layout/HeredocIndentation` changes the text of a
  `<<~` here-document that mixes spaces and tabs. This program prints `"a\n\tb\n"` before and
  `"     a\nb\n"` after `rubocop -x`, where `\t` stands for a tab:

  ```text
  x = <<~EOS
        a
  \tb
  \tEOS
  puts x.inspect
  ```

- 2 files of sequel, `spec/extensions/provenance_spec.rb` and
  `spec/extensions/unused_associations_spec.rb`: `Layout/TrailingWhitespace` removes spaces inside a
  multi-line regular expression and inside a here-document. In the first file a line ends in a
  backslash and a space, so removing the space also joins two lines of the expression. RuboCop
  documents this for here-documents with the option `AllowInHeredoc`.

`Lint/RedundantCopEnableDirective` removes a `rubocop:pop` without a `push` together with the line
break after it, so `a # rubocop:pop` followed by the line `b` becomes `a b`. rasp-ruby keeps the line
break. This is the cause of all 17 differences in the redundant directives, which are random test
files. No file of the 39 projects has this.

Two cops of RuboCop can write a broken regular expression. rasp-ruby reports the same offense there but
does not apply the correction. Examples with RuboCop's result:

| Cop                                   | Before                  | RuboCop writes      |
| ------------------------------------- | ----------------------- | ------------------- |
| `Style/RedundantRegexpCharacterClass` | `/[a] +/x`              | `/a]+/x`            |
| `Style/RedundantRegexpCharacterClass` | `/\u{61 62}+[a]abcdef/` | `/\u{61 62}+[a]f`   |
| `Style/RedundantRegexpEscape`         | `/\u{61 62}+\:abcdef/`  | `/\u{61 62}+\:aef/` |

12 more files have a syntax error for the Ruby version of their project. RuboCop leaves them alone
too, 6 of them are templates.

## Known gaps

- Cops of plugins such as rubocop-rails.
- The project index (`AllCops/UseProjectIndex`, off by default).
- ERB in a `.rubocop.yml`, and a remote configuration that is not in the cache.
- The options file `.rubocop`.
- Code that is nested more than 1000 levels deep is left as it is, with a message.
- Regular expressions that Ruby rejects and rasp-ruby accepts: a look-behind of variable length, a
  group that calls itself without end, and an escape that starts a range backwards (`[b-\u{41}]`).
- Source files with non-ASCII characters in a rare encoding such as CP437 or ISO-2022-JP: RuboCop
  converts them, rasp-ruby reports an unsupported encoding.

## Speed and size

Same files, one thread, without cache, on a busy machine, processor time:

| Project | Files | RuboCop `-x` | rasp-ruby |
| ------- | ----- | ------------ | --------- |
| puma    | 196   | 5.6 s        | 0.22 s    |
| gitlab  | 170   | 5.4 s        | 0.21 s    |

This is a build with optimisation level 2, not the release profile. The time includes the check
that the meaning of the code is the same. The size it adds to the binary is not measured yet.

## Next

1. The last 32 Style cops, and `Lint/Syntax`.
2. The corrections of all cops on the last projects, and a second run on the result.
3. The last differences of the parser on random input.
4. Wiring it into rasp, which is prepared.

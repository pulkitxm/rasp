# Notes on the fix safety work

Choices made where the task left room.

- A tool that runs and fails, and a file that cannot be read, end `rasp lint` with
  `2`, as they do on main.
- A file that `rasp fmt` cannot format, because it is not UTF-8 text, sqruff cannot
  parse it, or it never settles, is skipped and named as on main, and only `--strict`
  fails a run that writes. `rasp fmt --check` fails with `2` when a formatter never
  settles or stops, and when rasp does not know the Prettier `parser` of a file.
  Main passes for that parser. `rasp fmt --check` also fails for text from
  `--stdin-filepath` that is not UTF-8, because that text is the whole run. A file
  in another encoding is a counted skip there, as on main.
- A file over 10 MiB is skipped as on main, because it is mostly a generated
  bundle. The `max-file-size` finding says that the other rules did not check it.
- `rasp check` reads a file in another encoding, such as Latin-1, and reports what
  it finds. It never writes the file. Main counts it as skipped, so a strict run
  fails there and passes here when the file has no problem.
- A checksum list can hold one entry over several lines. rasp then takes every word
  near the digest as a possible name, and refuses the file only when the list holds
  its digest. rasp cannot compute BLAKE, SHA-3 and Go `h1:` digests, so in a list with
  one of those it refuses every file that a word names.
- `rasp lint` passes over a Python link that leads to no file, as on main. A link
  that leads to itself fails, as on main.
- Trailing blanks in an nginx string of several lines stay. rasp knows nginx by its
  directives, because `.conf` has many formats.
- rasp does not answer from memory after a run that left a refused file, so the
  next run names it too.
- `--exit-zero` is the only way to forgive a refused file. The run still names
  it.
- `rasp fmt` formats generated files, licence texts and test data, because it
  only changes the layout. Every other refused kind stays as it is.
- `[fix] include` follows each file: the nearest `rasp.toml` wins, and `--config`
  wins over all of them.
- A hash inside source code, such as a test that holds the hash of another
  source file, does not protect that file. Reading every hash in code as a list
  would refuse files that nothing checks.
- `rasp i18n` does not write a refused catalog. `extract --write` skips a refused
  component, names it and goes on with the others.
- `rasp i18n extract` skips a text whose key would sit below an existing message.
  It ran forever before.
- Only a finding that had a fix names the kind of file. A finding without a fix in
  a generated file reads as before and does not fail the run. RuboCop, Mago and
  ktlint say which findings they can fix, clippy sends the suggestion, and for
  Swift rasp makes the fix without writing it. Every finding of `dart analyze`
  counts as one with a fix.
- `// Do not edit by hand.` counts as a header only at the start of a line, and
  `Never change it manually` does not count, because people write both.
- A minified script has a line of 500 bytes or more, or more than two statements
  on each long line. A minified style sheet has more than one rule on each long
  line.
- `rasp lint --fix` asks RuboCop which findings of a refused file it would
  correct with the settings of the project, and throws the corrections away. Only
  findings of those cops name the kind of file. When RuboCop fails, every finding
  that it calls correctable does. The built-in Ruby cops are asked the same way.
- The fixes of the built-in Ruby cops are saved together with those of the other
  linters, so an edit made while rasp ran is kept.
- An installed RuboCop that ends with a code above 1 and does not name a broken cop
  fails the run, also when its report covers every file. A cop that breaks in it
  fails the run too and names the file, as a broken built-in cop does. RuboCop
  itself ends with code 1 there, so it was not seen before.
- While rasp asks an installed RuboCop about a refused file, RuboCop writes no file
  and changes no mode, and rasp writes nothing back. An edit made then is kept.
- `rasp lint --fix` fails for a Ruby file whose fixes were left out, such as a file
  in Latin-1 with a finding that has a fix. It was a warning on main.
  A finding that `rasp.toml` turns off does not count.
- A Ruby file whose corrections undo each other in an installed RuboCop is left alone
  and named, as with the built-in cops.
- `rasp lint` with a broken link and other names checks the other names and names
  the link in a warning, so `--strict` fails. Alone, the link is no such path.
- A script over 128 KB, one with more than 1,000 levels of brackets, one with a syntax error,
  and every script in a build without the `js` feature are not parsed. Everything
  between the first and the last back quote then counts as a value.
- `check`, `lint`, `spell`, `fmt`, `deadcode`, `doctor` and `i18n` finish and give
  their own exit code when nobody reads their output to the end. On main most of
  them stopped there with `0`, also after an error. `i18n translate` still stops,
  so that it asks for no more translations, and so do the other commands.
- `rasp lint` refuses a name such as `-b.swift` and asks for `./-b.swift`. It read
  the name as an option and linted, or fixed, the whole project.
- `rasp fmt -ql` lists files as `-l -q` does. It wrote them.
- `rasp lint --fix` with only names that lead nowhere fixes nothing. On main a
  missing `.js` file, a broken link, a name that is not UTF-8 or a name after `--`
  that starts with a dash made it fix the whole project.
- `rasp lint` names a file whose name is not UTF-8 in a warning when a linter
  other than ruff or oxlint would read it, and `--strict` fails. It said nothing.
- A Swift file that `.swiftlint.yml` or `.swift-format-ignore` leaves out, and a
  Rust file that `ignore` in `rustfmt.toml` leaves out, count as skipped. They do
  not fail a strict run, because the project asked for it.

Not done, and the same on main:

- `--` directly after `rasp lint` or `rasp fmt` is lost, so `rasp fmt -- -b.js`
  is refused. `./-b.js` works, and so does `--` after another option or name.
- `rasp lint --fix --diff` and `--fix --no-fix` write fixes to files that ruff does
  not read, and `--exclude` of `rasp lint` applies to Python only.
- `rasp lint` with only a named file that no linter reads, such as `x.txt`, prints
  nothing and passes, also with `--strict`.
- A file whose name is not UTF-8 counts as skipped also when the config of its
  linter leaves it out, so `--strict` fails for it.
- `rasp lint` counts a Swift file that is not UTF-8 text as skipped and passes.
- A Swift file with an `#if compiler` branch for a newer compiler is checked
  without some rules. rasp names the file and the rules, and `--strict` passes.
- `rasp run` does not start its task and exits `0` when nobody reads its output.
  `rasp schema validate` exits `0` there for a broken config, and `rasp files`
  exits `1`.
- `rasp lint --help`, `rasp lint --watch` and `rasp lint` with an unknown option
  stop with a panic (exit code 101) when nobody reads their output.
- On Windows two runs that remove the same cache folder at once can fail with
  "used by another process" (os error 32), because `src/cache/removal.rs` tries
  again only for other errors. Its test
  `a_folder_is_removed_although_others_finish_what_was_left` failed so once.
- `rasp fmt --check` does not name a cop of the project that breaks in RuboCop.
- `ktlint` can need a second `rasp lint --fix` for a last line without a line
  break that ends in blanks.
- `rasp lint --fix` rewrites PHP in Latin-1 with Mago, byte for byte outside the
  fix. `rasp check --fix` leaves such a file alone.
- `hostile_trees` has one test that fails when it runs as root, because root can
  read every file.

Not done, and new:

- A C# file is left alone when a string of several lines has strings in its
  holes, so its other trailing blanks are reported and not removed.
- An apostrophe in a comment of a `justfile` recipe that is not a shell script
  makes rasp report the blanks of the file and not remove them.
- A Lua string of several lines inside an nginx file loses its trailing blanks, as
  on main.

- A `<pre>` or `<textarea>` that only a comment names holds the blanks after it, so
  they are reported and not removed.

The commits keep the author that the environment has set.

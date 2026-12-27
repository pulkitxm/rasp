NOT FINISHED: the last test runs are still going.

# RV71: review of land-71

Base: land-71 at 4b4961e7f, on main at ca7944cbe. The review began on wip-land-71 at 3b8ada48b; land-71 adds to it only the repair of the pipe, which it took from this branch, and its report. main moved to 6d9502287 (#1034) in the meantime. It stays out, as the task says.

## Repairs, one commit each

1. **Keep a trait whose methods only conditional code calls**: `rasp lint --fix` removed the import of a trait whose methods are called only under a `cfg` that is off here. Tests in `tests/rust_unchecked.rs`.
2. **Keep an import that only a file for another system reaches**: the same for an import that is used through a file that only another system compiles. Tests in `tests/rust_unchecked.rs`.
3. **Do not wait for a pipe beside the files of a step**: a named pipe beside a cached lint step made `rasp run` wait for ever. Already in land-71 with the same text, so no commit of this branch any more.
4. **Report the same as rubocop-rspec for four kinds of descriptions and arguments**: `PendingWithoutReason`, `SingleArgumentMessageChain`, `DescribedClass`, `ExcessiveDocstringSpacing`. Cases in `crates/rasp-ruby/tests/rspec.txt`, recorded from the real RuboCop.
5. **Keep the code where a correction of rubocop-rspec changes what a test checks**: `SubjectDeclaration`, `ReceiveMessages`, `Dialect`, `DescribedClass`, `ExpectChange`, `PredicateMatcher`, `EmptyExampleGroup`, and `#@x` in descriptions.
6. **Keep the code where a correction of rubocop-sorbet does not run**: `EnforceSignatures`, `ForbidTStruct`, `ForbidTTypeAlias`, `BlockMethodDefinition`, `BuggyObsoleteStrictMemoization`, `ForbidTMust`, `ForbidTCast`, `ForbidTLet`, `ForbidTUnsafe`, `EmptyLineAfterSig`.
7. **End the reading of a deep signature in a comment and of a block in a block**: a deep RBS comment overflowed the stack and ended rasp.
8. **Leave out a correction that changes the text of a heredoc**: `Style/GuardClause` and `Style/IfInsideElse` moved code or a comment into the text, exchanged branches exchanged the texts, and a Layout cop together with another cop indented the text. The result parsed each time, so no check saw it. Two faults of this repair were found by the tests afterwards and have commits of their own: **Keep the text of a heredoc with other than ASCII letters** (it crashed on such a text) and **Let the text of a heredoc inside another move with it** (it refused a correct indentation).
9. **See the names that a regular expression sets as local variables**: `/(?<year>\d+)/ =~ s` sets `year`; a rewritten loop or condition called a method `year`.
10. **Find the here-documents of a line without going through those of the file**: quadratic time in `Layout/SingleLineBlockChain`. No test of its own: the result is the same, only the time differs (24,000 lines took 15 s in a debug build).
11. **Match a text against a regular expression in the generated Ruby programs**: `scripts/ruby-behavior.py` wrote `s =| /b/` for `s =~ /b/`, so no program ever tested it.
12. **Read a script with lone carriage returns as lines**: with `end_of_line = cr`, which the batch lets come from `.editorconfig`, the second run of `rasp fmt` wrote `{" "}` into JSX and so changed the page. Test: `lines_that_end_with_a_carriage_return_add_no_text_to_a_page`.
13. **Say which corrections of a heredoc are left out**: the text for 8 in DIVERGENCES.md.

Each new case was run once without its repair and failed then, except 10, 11 and 13.

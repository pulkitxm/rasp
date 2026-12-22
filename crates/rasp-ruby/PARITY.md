# Parity with RuboCop

The reference is RuboCop 1.93.0 with rubocop-ast 1.54.0 and parser 3.3.14.0, as pinned in
`.github/actions/parity-tools/action.yml`.

Last update: 2026-12-22, 05:30 UTC.

## State

| Part                           | Files compared | Identical | Different |
| ------------------------------ | -------------- | --------- | --------- |
| Syntax tree and node locations | 4000           | 3998      | 2         |
| Tokens and comments            | 4000           | 3980      | 20        |
| `--fix-layout` output          | 0              | 0         | 0         |
| Lint offenses                  | 0              | 0         | 0         |

Nothing is wired into rasp's commands. No cop is ported yet.

## Test data

The files come from the source archives of 1480 public Ruby projects in the Ubuntu 24.04
archive, at fixed versions: 96712 Ruby files, and 306 of the projects have a `.rubocop.yml`.
The 4000 files above are a sample across all projects. The archives are used in place of git
clones, so a version is a release and not a commit.

## Causes of the differences

Syntax tree:

- 1 file: an integer of more than 127 bits, which only the dump used for the comparison prints
  differently.
- 1 file: the start of a character literal that holds a no-break space.

Tokens:

- 8 files: a second here-document that starts on the same line as another one.
- 12 files: single cases, mostly where a string with a backslash before the newline is split.

Files the parser rejects: 455 of 96712. In a sample, most are templates or have an invalid encoding. Others
use syntax from Ruby 3.2 and later, which the parser does not know yet. Such a file is left as it
is.

## Speed and size

Not measured yet. The parser reads all 96712 files in 82 s on one core.

## Next

1. Node helpers, node patterns, the source rewriter, the cop runner and the configuration loader.
2. The 100 Layout cops, up to a byte-identical `--fix-layout`.
3. Syntax from Ruby 3.2 and later.
4. Style and Lint, most used first.

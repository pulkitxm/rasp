# Pull requests 809, 812, 813, 814, 817, 839

This file is only on wip-wip-pr-fixes-2-g4.

State at 21:15 UTC on 2026-12-24.

- 817 fuzz-comments-1: wip-pr-fixes-2-g4 holds all of it up to 007997bee and more,
  and is merged with main. Merge that branch in its place. The jobs of 007997bee
  were cancelled, none failed.
- 809 ruby-builtin-safe (97c73b810): every job is green, but it is in conflict with
  main in _typos.toml, crates/rasp-oxc-formatter/Cargo.toml, overview.astro,
  src/fmt/discover.rs, src/fmt/mod.rs and the config-unknown-key fixture. For
  Cargo.toml and discover.rs take the lines of main, both sides are the same
  clippy fix.
- 812 rust-dart-safe (5c3d0ebec) and 813 check-safe (0152c5824): merged with main,
  their jobs wait for runners. The head of 813 before that merge was green.
- 814 dart-safe (a8fcd4445): the Windows failure was
  a_run_reads_every_file_once_and_only_for_rules_that_are_on, 120 reads instead
  of 60. The test folder is canonical, with the long Windows prefix, and the paths
  from a uri are not. 053e3b6a4 on the branch is about that, and no Windows job
  has run since. In conflict with main in _typos.toml, overview.astro and
  src/tools/mod.rs.
- 839 wide-crashes (2d55258d1): its jobs were cancelled. In conflict with main in
  eval/gate.py, eval/gate.toml, eval/test_gate.py and eval/wide.toml.

The session of wip-pr-fixes-2-g3 works on the conflicts of 809, 812, 813 and 839.

## Choices

- No push to a branch of a pull request, as other sessions reconcile those.
- The commits keep the author that the session has. A grep for that name in the
  log finds the author lines and nothing else.
- An ignored union or intersection keeps its operator and gets parentheses where
  the operator needs them, also as the return type of an arrow function.
  DIVERGENCES.md says so.

## Left, main does the same

- X extends (// prettier-ignore, then a conditional type) formats the ignored type
  and joins two // comments into one.
- (A // e, then a comment of several lines)[] prints // e behind the ].
- X | (B | C, then /* 1 */ on its own line) /* 2 */; prints /* 2 */ first.
- Two // comments before a type in brackets can be joined in reverse order.
- @if a, /* c */ ,{ stops a debug build. Two commas are not valid Sass.
- --x: a // c, then ; on the next line, prints the ; behind the comment.
- @import "a", url( /*e*/b.css ) gets a space, and url(http://x.com/a/*b*/c.css) in
  a list is refused.
- b: c // d, then , /* e */ f in Less gives output that less.js rejects, as with
  Prettier.
- .a/* c, then */when (@b) is refused in Less.
- ;, then // prettier-ignore on the same line, does not cover the next statement.

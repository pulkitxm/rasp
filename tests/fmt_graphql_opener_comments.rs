#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::Path;

use prettier::{assert_matches_prettier, format_stdin};

const BEHIND_A_BRACE: &str = "type A { # one
  a: B
}

enum C { # one

  # two
  D
}

extend type E {# one
  a: B
}

input F
{ # one
  a: B
}

interface G { # one
  # two

  a: B
}

{ # one
  a { # two
    b( # three
      c: 1
      # four
      d: 2
    )
  }
}
";

const KEPT_IN_PLACE: &str = "type A implements B & C { # one
  a: D
}

type E @f { # one
  # two
  a( # three
    b: Int
  ): C
}

{
  a
    # one
    @b(c: 1)
}
";

#[test]
fn a_comment_behind_an_opening_bracket_stays_on_its_line() {
    assert_matches_prettier("a.graphql", BEHIND_A_BRACE);
}

#[test]
fn a_comment_behind_a_bracket_passes_no_code() {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let output = format_stdin(rasp, &["fmt"], "a.graphql", KEPT_IN_PLACE);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), KEPT_IN_PLACE);
}

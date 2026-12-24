#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const LISTS: &str = ".a {
  background-image:
    linear-gradient(89deg, red 6.35%, blue 90.29%),
    // dots
    conic-gradient(from 0deg at 2px 2px, transparent 75%, var(--agent-card--header-dot-color) 75% 100%),
    // short fn
    rgb(1, 2, 3),
    // word
    red,
    /* block */
    conic-gradient(from 0deg at 2px 2px, transparent 75%, var(--agent-card--header-dot-color) 75% 100%),
    // two words
    url(a.png) no-repeat;
}
";

const POSITIONS: &str = ".a {
  background-image:
    // first
    conic-gradient(from 0deg at 2px 2px, transparent 75%, var(--agent-card--header-dot-color) 75% 100%),
    // multi
    url(a.png) no-repeat conic-gradient(from 0deg at 2px 2px, transparent 75%, var(--agent-card--header-dot-color) 75% 100%),
    /* short */ rgb(1, 2, 3),
    /* glued */ conic-gradient(from 0deg at 2px 2px, transparent 75%, var(--agent-card--header-dot-color) 75% 100%);
  transition: opacity 1s ease, // c
    transform 1s ease;
}
$list: a,
  // c
  conic-gradient(from 0deg at 2px 2px, transparent 75%, var(--agent-card--header-dot-color) 75% 100%);
";

#[test]
fn commented_list_entries_indent_their_function_arguments() {
    assert_matches_prettier("lists.scss", LISTS);
}

#[test]
fn first_and_multi_part_commented_entries_keep_their_indent() {
    assert_matches_prettier("positions.scss", POSITIONS);
}

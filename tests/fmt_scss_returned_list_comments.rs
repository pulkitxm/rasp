#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::PathBuf;

use prettier::{assert_matches_prettier, format_stdin};

const LISTS: &str = "@function make($a, $b) {
  @return shade(1),
    // about the second
    shade($a);
}

@function plain($a, $b) {
  @return shade(1), shade($a);
}

@debug shade(1),
  // about the second
  shade($a);
";

#[test]
fn a_comment_between_the_entries_of_a_returned_list_is_kept() {
    assert_matches_prettier("lists.scss", LISTS);
}

#[test]
fn formatting_again_changes_nothing() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let once = format_stdin(&rasp, &["fmt"], "lists.scss", LISTS).stdout;
    let once = String::from_utf8_lossy(&once);
    let twice = format_stdin(&rasp, &["fmt"], "lists.scss", &once).stdout;
    assert_eq!(String::from_utf8_lossy(&twice), once);
}

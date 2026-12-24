#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::PathBuf;

use prettier::{assert_matches_prettier, format_stdin};

const SOURCE: &str = "@keyframes a {
  @for $i from 0 through 10 {
    #{$i * 10}% {
      left: #{$i}% #{$i}%;
    }
  }
}

@keyframes b {
  0%,
  #{$i}%,
  #{$j}.5% {
    left: 0;
  }

  #{$k}0% {
    left: 1px;
  }
}

@keyframes c { #{$i}% { left: 0; } #{$i + 1}%, 50% { left: 1px; } a#{$i}#{$j}% { left: #{$i}%; } }
";

#[test]
fn keyframes_with_interpolated_percentages() {
    assert_matches_prettier("input.scss", SOURCE);
}

#[test]
fn keyframes_below_a_comment_with_a_colon() {
    let source = "@keyframes x {\n  // step: first\n  #{$i}% {\n    left: 0;\n  }\n}\n";
    assert_matches_prettier("input.scss", source);
}

#[test]
fn two_line_comments_before_a_flag_stay_apart() {
    let rasp = PathBuf::from(env!("CARGO_BIN_EXE_rasp"));
    let source = "$a: 1 // one\n// two\n!default;\n";
    let output = format_stdin(&rasp, &["fmt"], "input.scss", source);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(
        !text
            .lines()
            .any(|line| line.contains("one") && line.contains("two")),
        "{text}"
    );
    assert!(text.contains("!default;"), "{text}");
}

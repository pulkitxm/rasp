#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SCSS: &str = ".a {
  left: calc(-1 * var(--spacing--4xs)); // Hide link border under card border so it's not visible
  left: calc(-1 * var(--spacing--4xs)); /* Hide link border under card border so it's not visible */
  left: calc(-1 * var(--x)); // short
  left: translate(-1px, var(--spacing--4xs)); // Hide link border under card border so it's visible
  color: rgba(0, 0, 0, 0.5); // Hide link border under card border so it's not visible when hovered
  margin: 0 auto; // Hide link border under card border so it's not visible when hovered or focused
  // own line
  left: calc(-1 * var(--spacing--4xs));
}
";

const LESS: &str = "@w: 1px;
.a {
  left: calc(-1 * var(--spacing--4xs)); // Hide link border under card border so it is not visible
  color: fade(@black, 50%); // Hide link border under card border so it is not visible when hovered
  margin: 0 auto; // short
}
";

#[test]
fn trailing_line_comments_count_toward_the_scss_line_width() {
    assert_matches_prettier("comments.scss", SCSS);
}

#[test]
fn trailing_line_comments_count_toward_the_less_line_width() {
    assert_matches_prettier("comments.less", LESS);
}

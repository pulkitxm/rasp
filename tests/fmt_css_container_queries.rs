#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "@container style(--a > 10px) {
  a {
    b: c;
  }
}

@container n style(10px <= --a <= 20px) and (width > 400px) {
  a {
    b: c;
  }
}

@container style(var(--a) = 3) or style((--b: c) and (--d < 2)) {
  a {
    b: c;
  }
}

@container scroll-state((stuck: top) or (snapped: x)) {
  a {
    b: c;
  }
}

@container scroll-state(not (stuck: top)) {
  a {
    b: c;
  }
}

@container not style(--a: b) {
  a {
    b: c;
  }
}
";

#[test]
fn range_and_scroll_state_queries() {
    assert_matches_prettier("input.css", SOURCE);
}

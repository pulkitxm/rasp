#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const JS: &str = "if (a) {
    return css`
      ${a}
      ${b}
      ${c}

      ${d}
      color: red;
      ${e};
      ${f}
      &:hover { color: red }
      color: red;
      ${g}
      &:hover { color: red }
      color: red
    `;
}
const b = css`
  ${a}
  ${b}
  /* c */
  ${b}
  // d
  ${c}
  ${c}
  a { ${a}; ${b}; }
  a { ${a} ${b} }
`;
";

#[test]
fn consecutive_placeholders_keep_their_source_lines() {
    assert_matches_prettier("styles.js", JS);
}

#[test]
fn glued_placeholders_and_comments_after_a_run_are_formatted() {
    assert_matches_prettier(
        "styles.js",
        "const a = () => {
    return css`
        ${a}${b}
        color: red;
        margin: 0;
    `;
};
const b = css`
  ${a}
  ${b} // x
  &:hover { color:red }
`;
const c = css`
  ${a}
  ${b} /* x */
  .x { color:red }
`;
const d = css`
  ${a}\u{3000}x;
  color:red;
`;
",
    );
}

#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const JS: &str = "const a = () => css`
    ${fadeIn} 0.2s ease-out;
  `;
const b = css`
    color:red;
    ${fadeIn}ms  ease;
  a { ${fadeIn}   0.2s ease-out  ;
    ${x} b; }
  ${a} ${b} .5s;
  ${mixin}
  color: red;
  ${mixin};
  margin: ${a} 0 ${b} 1px;
`;
";

#[test]
fn placeholder_statements_with_text_are_formatted() {
    assert_matches_prettier("styles.js", JS);
}

#[test]
fn placeholders_in_strings_comments_and_ignored_code_keep_their_spaces() {
    assert_matches_prettier(
        "styles.js",
        "const a = css`
  color:red;
  ${x}   a   b;
  /* x; */
  ${a}   b;
  // y;
  ${a}   c;
  content: \"a; ${x}   b;\";
  background: url(\"data:image/svg+xml;${x}   b;\");
  /* a; ${a}   b; */
  // z; ${a}   b;
  /* prettier-ignore */
  ${a}   b;
  ${a} ${b}   c;
  ${é} \"é;  é\"   b;
  .x { /* prettier-ignore */
    .y { ${a}   b; }
  }
  ${a}   f(a,  b) c;
  ${a}${b}   c   d;
`;
",
    );
}

#[test]
fn placeholders_with_text_keep_carriage_returns() {
    assert_matches_prettier("styles.js", &JS.replace('\n', "\r\n"));
}

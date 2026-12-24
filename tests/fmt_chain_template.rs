#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const TS: &str = "function f() {
  return this.#store.prepare(`
      SELECT a
  `).all(build);
}
const rows = store.prepare(`
  a
`).all().map((x) => x);
store.run(`
x`).done();
store.run(`
  alone
`);
";

#[test]
fn multi_line_template_arguments_break_inside_a_member_chain() {
    assert_matches_prettier("chain.ts", TS);
}

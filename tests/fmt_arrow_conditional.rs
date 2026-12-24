#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const TS: &str = r#"const { first, second, thirdxxxxxxxxxxxxxxxxxxxxxxxxx } = createThing((value) =>
  isKnown(value) ? new Promise<string>((resolve) => list.push(resolve)) : "aaaaaaaaaaaaaaaaaaaa",
);
const nameOfxxxxxxxxxxxxxxx = (availability: SomeAvailability): string | null =>
  availability.state === "nothing" ? NO_FILE_IS_AVAILABLE_AT_ALL : availability.state;
const curried = (a) => (b) => (test ? aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa : bbbbbbbbbbbbbbbbbbbbb);
call((a) => (b) => (test ? aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa : bbbbbbbbbbbbbbbbbbbbbbbbbb));
call((a) => /* c */ (test ? aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa : bbbbbbbbbbbbbbbbbbbbbbbbbb));
call((a) => // c
  (test ? aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa : bbbbbbbbbbbbbbbbbbbbbbbbbb));
call((a) => ({ a }).a ? aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa : bbbbbbbbbbbbbbbbbbbbbbbbbb);
call((a) => (test ? b : c));
"#;

const JS: &str = "call((a) => /** @type {A} */ (test ? aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa : bbbbbbbbbbbbbbbbbbbbbb));
";

#[test]
fn conditional_arrow_bodies_break_like_prettier() {
    assert_matches_prettier("arrow.ts", TS);
    assert_matches_prettier("cast.js", JS);
}

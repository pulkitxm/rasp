#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const FUZZ_FIND: &str = include_str!("fixtures/fuzz/comment-lines-before-union.ts");

const ALIASES: &str = "type A1 = // a
  /* b */ A | B;
type A2 = // a
  /* b */
  A | B;
type A3 = /* a */ // b
  /* c */ A | B;
type A4<T> = // a
  /* b */ /* c */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName;
type A5 = // a
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName;
type A6 = /* a */
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName;
type A7 = // a
  /*
   * b
   */ A | B;
type A8 = // a
  /* b */ { a: 1 } | null;
type A9 = // a
  /* b */ | A | B;
type A10 = // a
  | /* b */ A | B;
type A11 = // a
  /* b */ (A | B);
type A12 = // a
  /* b */ FirstVeryLongTypeName | /* c */ SecondVeryLongTypeName | /* d */ ThirdVeryLongTypeName;
type A13 = A /* a */ | /* b */ B;
type A14 = A // a
  | /* b */ B;
type B1 = // a
  /* b */ A & B;
type B2 = // a
  /* b */ FirstVeryLongTypeName & SecondVeryLongTypeName & ThirdVeryLongTypeName;
type B3 = // a
  /* b */ { a: 1 } & null;
type B4 = A /* a */ & /* b */ B;
";

const POSITIONS: &str = "function parameter(a: // a
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName) {}
function returned(): // a
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName {}
let generic: Array<// a
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName>;
let annotated: // a
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName;
type Tuple = [// a
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName, 1];
interface Member { x: // a
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName }
type Extends<T> = T extends
  // a
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName ? 1 : 2;
type Branch<T> = T extends 1 ?
  // a
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName : 2;
function intersection(a: // a
  /* b */ FirstVeryLongTypeName & SecondVeryLongTypeName & ThirdVeryLongTypeName) {}
let short: /* a */ A | B;
function inline(a: /* a */ A | B): /* b */ C | D {}
";

const PARENTHESES: &str = "type A1 = C & (// a
  /* b */ A | B);
type A2 = C & (/* a */
  /* b */ FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName) & D;
type A3 = C & (// a
  // c
  /* b */ { a: 1 } | null);
type A4 = C & (// a
  /*
   * b
   */ A | B);
type A5 = Z | (C & (// a
  /* b */ A | B));
type A6 = C &
  // a
  (A | B);
let a7: C & (// a
  /* b */ A | B);
";

const LONG: &str = "FirstVeryLongTypeName | SecondVeryLongTypeName | ThirdVeryLongTypeName";

const BEFORE_THE_PIPE: &str = "type A1 = // a
  /** @type {X} */ LONG;
type A2 = // a
  /** @satisfies {X} */ LONG;
type A3 /*
 * a
 */ = /* b */ LONG;
type A4<T> = T extends /* a */
  /* b */ LONG ? 1 : 2;
type A5 = // a
  /* b */ | ({ a: 1 } | null);
type A6 = A | (
  /* a */ // b
  LONG);
type A7 = A | (
  /* a */ /* b */
  LONG) | B;
type A8 = A | (
  /* a */
  /* b */ | { a: 1 });
type A9 = B[/* a */
  /* b */ (A | B)];
";

const ONE_UNION_IN_PARENTHESES: &str = "type A1 = /* a */
  | (LONG);
type A2 = | /* a */
  (/* b */ LONG);
type A3 =
  /** a */
  | // b
  (| (A | B));
type A4 = [/* a */
  | (LONG), 1];
type A5 = /* a */
  | (A | B);
type A6 = /* a */
  | (({ a: 1 } | null));
";

const STABLE_ON_THE_SECOND_RUN: &str = "type A1 = // a
  /* b */ (LONG);
type A2 = [/* a */
  /* b */ LONG];
type A3 = /* a */
  /* b */ | (LONG);
let a4: /* a */
  // c
  /* b */ ((LONG));
type A5 /*
 * a
 */
/* b */ = LONG;
type A6<T> = T extends 1 ? // a
  /* b */ LONG : 2;
";

const IN_UNION: &str = "type A1 = Z | (// a
  /* b */ A | B);
type A2 = Z | (// a
  // c
  /* b */ A | B) | Y;
type A3 = Z | (/* a */
  /* b */ { a: 1 } | null);
";

const IN_UNION_FORMATTED: &str = "type A1 =
  | Z // a
  | (/* b */ A | B);
type A2 =
  | Z // a
  // c
  | (/* b */ A | B)
  | Y;
type A3 = Z /* a */ | (/* b */ { a: 1 } | null);
";

#[test]
fn a_block_comment_after_a_line_comment_is_printed_once_before_the_union() {
    assert_matches_prettier("found.ts", FUZZ_FIND);
}

#[test]
fn the_comments_before_the_first_member_of_an_alias_stay_in_order() {
    assert_matches_prettier("aliases.ts", ALIASES);
    assert_matches_prettier("aliases.tsx", ALIASES);
}

#[test]
fn the_comments_before_a_union_stay_in_place_in_every_type_position() {
    assert_matches_prettier("positions.ts", POSITIONS);
}

#[test]
fn the_comments_inside_the_parentheses_of_a_union_stay_there() {
    assert_matches_prettier("parentheses.ts", PARENTHESES);
}

#[test]
fn comments_that_belong_to_the_union_stay_before_its_first_pipe() {
    assert_matches_prettier("before.ts", &BEFORE_THE_PIPE.replace("LONG", LONG));
}

#[test]
fn a_union_that_only_holds_another_union_prints_one_pipe() {
    assert_matches_prettier("one.ts", &ONE_UNION_IN_PARENTHESES.replace("LONG", LONG));
}

#[test]
fn a_comment_prettier_moves_on_its_second_run_is_moved_on_the_first() {
    let source = STABLE_ON_THE_SECOND_RUN.replace("LONG", LONG);
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let output = prettier::format_stdin(rasp, &["fmt"], "stable.ts", &source);
    assert_eq!(output.status.code(), Some(0));
    let formatted = String::from_utf8_lossy(&output.stdout);
    assert_eq!(formatted.matches("/* b */").count(), 6);
    assert_eq!(formatted.matches("| /* b */ First").count(), 6);
    assert_matches_prettier("stable.ts", &formatted);
}

#[test]
fn a_comment_in_the_parentheses_of_a_member_stays_with_it() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for source in [IN_UNION, IN_UNION_FORMATTED] {
        let output = prettier::format_stdin(rasp, &["fmt"], "members.ts", source);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&output.stdout), IN_UNION_FORMATTED);
    }
}

#[test]
fn windows_line_endings_and_a_byte_order_mark_change_nothing() {
    assert_matches_prettier("crlf.ts", &ALIASES.replace('\n', "\r\n"));
    assert_matches_prettier("bom.ts", &format!("\u{feff}{ALIASES}"));
}

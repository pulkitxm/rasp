#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use std::path::Path;
use std::process::Command;

use prettier::assert_matches_prettier;

const SOURCE: &str = "type A = //
  /**/ D | E;
type B = //
  /* c */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
type C =
  // é
  /* c */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
type D = // c
  /* d */ /* e */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
type E = // c
  /* d */ { a: string } | null;
type F = // c
  /* d */ | A | B;
type G = // c
  /* d */ (A | B);
type H = // c
  /* d */
  A | B;
type I = // c
  /* d */ | A;
type J = // c
  /* d */ (A | B) | C;
type K = // c
  /* d */ A & B;
type L = // c
  /* d */ (A | B)[];
type M = /* c */
  /* d */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
let n: // c
  /* d */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb;
";

const IN_PARENTHESES: &str = "type A = & D & (//
 /* k */E | G);
type B = D & (// c
 /* k */E | G);
type C = D & (
 // c
 /* k */ E | G);
type D = D & /* j */ (// c
 /* k */E | G) & F;
type E = D & (/* k */ E | G);
type F = D & (// c
 /* k */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb);
type G = { a: b } & (// j
 /* k */ E | G);
type H = D & (// j
 /* k */ { a: b } | null);
type I = D & /* a */ (/* b */ // j
 /* k */ E | G);
type J = D & (
 /* k */ E | G);
type K = D & (
 // c
 /* k */
 E | G);
type L = D & (
 /* a */ /* b */ // c
 E | G);
type M = D & (
 // a
 /* b */ /* c */ E | G);
type N = (// c
 /* k */ E | G) | F;
";

const MEMBERS: &str = r#"type T1 = X extends Y ?
  // a
  /* k */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb : C;
let t2:
  // a
  /** m
   */ /* k */ A | B;
type T3 = D & (
  /**
   * m
   */ /* k */ A | B);
type A1 = Q |
 /* k */ (A | B);
type A2 = Q | (
 /* k */ A | B);
type A3 = Q | // y
 /* k */ (A | B);
type A4 = Q | (// y
 /* k */ A | B);
type A5 = Q | (
 // x
 /* a */ /* k */ A | B);
type A7 = Q | /* k */ (A | B);
type A8 = Q | (
 // x
 /* d
  * e */ A | B);
type A9 = Q & (
 /**
  * Doc
  */ B | C);
type B1 =
 // c
 /* d
  * e */ B | C;
let b2: // c
 /* d
  * e */ B | C;
type B3 = Q & (
 // c
 /* d
  * e */ B | C);
type B4 = // c
 /* d
  * e */ B | C;
type B5 = keyof (
 /* k */ E | G);
type B6 = (
 /* k */ E | G)[];
type B7 = (
 /* k */ E | G)["a"];
type B8 = Q | (
 // prettier-ignore
 /* k */ E   |   G);
type B9 = Q | ( // prettier-ignore
 /* k */ E   |   G);
type C1 = Q
 // s
 | /* k */ (A | B);
type C2 = Q | (
 // x
 /* k */ | A);
type C3 = Q | (
 // x
 /* k */ | (A | B));
const d1 = foo as (
  /** loose */ { kind: "a"; value: string } | { kind: "b"; value: number }
)[];
type D2 = D & (/* k */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | B);
type D3 = keyof (
  /* k */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | B);
type D4 = (
  /* k */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | B)["a"];
type D5 = D | (
  /* k */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | B);
"#;

const AROUND_A_PARENTHESIS: &str = "type A1 = Q | // k
(/* j */ B | C);
type A2 = Q | // k
(/* prettier-ignore */ B   |   C);
type A3 = Q | (R | // k
(/* j */ B | C));
type A4 = Q | /* k */
(/* j */ B | C) | D;
type A5 = Q |
// k
(/* j */ B | C);
type A6 = Q |
/* k */
(/* j */ B | C);
type A7 = Q |
/* k */ (/* j */ B | C);
type A8 = Q | // k
/* i */ (/* j */ B | C);
type A9 = Q | (// y
 /* k */ A | B);
type B1 = Q | // k
(// y
 /* k */ A | B);
type B2 = Q |
// k
(// y
 /* k */ A | B);
type B3 = Q | // k
(/* j */
A | B);
type B4 = Q | // k
/* i */ (A | B);
type A = Q | (
 // x
 /* a */ /* k */ A | B);
type B = Q | (
 /* a */ /* k */ A | B);
type C = Q |
 /* a */ /* k */ (A | B);
type D = Q |
 /* a */ (/* i */ /* k */ A | B);
type E = Q | // a
 (/* i */ /* k */ A | B);
type F = Q | (/* i */ // a
 /* k */ A | B);
type H = Q | (/* i */
 /* k */ A | B);
type I = Q | (/* i */
 /* k */ /* l */ A | B);
type J = Q | // a
 (/* i */
 /* k */ A | B);
type K = Q |
 /* a */ (/* i */
 A | B);
type T = Q | // x
  /** @type {Y} */ (A | B);
type T2 = Q | /* x */
  /** @satisfies {Y} */ (A | B);
type T3 = Q | ( // x
  /** @type {Y} */ A | B);
type F = D & (
  /** @type {Y} */ A | B);
type F2 = D & (
  // a
  /** @type {Y} */ A | B);
let x: (
  // a
  /** @type {Y} */ A | B) | Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa;
type K1 = Q |
  /** @type {X} */ (B | C);
type PA1 = Q | /* k */
(/* prettier-ignore */ (B   |   C));
type PA2 = Q | // k
(/* j */ (B   |   C));
type PA3 = Q | /* k */
(/* j */ (B   |   C));
type PA5 = Q
/* j */
| /* i */ (
/* k */ B   |   C);
type PA6 = Q
// j
| /* i */
B;
type PA7 = Q
// j
| // k
B;
type PA8 = Q | ( // x
 ( /* k */ B | C));
type PA9 = Q
// j
| // k
(/* l */ B | C) | D;
type PB1 = Q /* j */ | /* i */
 B;
type PB2 = Q // j
| /* i */
 B;
type R1 = D & (
  /** Has a @type field. */
  // @ts-ignore
  Bad<1> | null);
let r2: (
/** @type {Y} */
// c
B | null) | C;
type SB = (Q | R
// j
) | /* i */ (
/* k */ B | C);
type SC = (Q | (R // a
) | /* b */ (
/* c */ S | T)) & U;
type SD = (Q
// j
) | /* i */
B;
type SE = (Q
// j
) | // i
B;
";

#[test]
fn a_block_comment_under_a_line_comment_leads_the_first_member() {
    assert_matches_prettier("input.ts", SOURCE);
}

#[test]
fn a_block_comment_in_parentheses_stays_inside() {
    assert_matches_prettier("input.ts", IN_PARENTHESES);
}

#[test]
fn a_member_of_a_union_moves_its_comments_above_the_operator() {
    assert_matches_prettier("input.ts", MEMBERS);
}

#[test]
fn only_a_line_break_inside_the_parentheses_moves_the_comments_inside_them() {
    assert_matches_prettier("input.ts", AROUND_A_PARENTHESIS);
}

#[test]
fn a_comment_after_the_operator_stays_below_the_one_before_it() {
    let source = "type A = Q\n// j\n| /* prettier-ignore */ (\n/* k */ B   |   C);\n";
    let formatted =
        "type A =\n  | Q\n  // j\n  /* prettier-ignore */\n  /* k */\n  | (B   |   C);\n";
    assert_formats_with("{}", "input.ts", source, formatted);
    assert_formats_with("{}", "input.ts", formatted, formatted);
}

#[test]
fn it_stays_inside_with_the_operator_first() {
    let config = r#"{"experimentalOperatorPosition":"start"}"#;
    let source = "type A = D & (\n  // c\n  /* k */ E | G);\n";
    let formatted = "type A = D\n  // c\n  & (/* k */ E | G);\n";
    assert_formats_with(config, "input.ts", source, formatted);
    assert_formats_with(config, "input.ts", formatted, formatted);
}

#[test]
fn an_ignore_comment_before_the_operator_does_not_lose_the_next_one() {
    let config = r#"{"experimentalOperatorPosition":"start"}"#;
    let source = "type A = D & (\n  // prettier-ignore\n  /* k */ E | G);\n";
    let formatted = "type A = D\n  // prettier-ignore\n  & (/* k */ E | G);\n";
    assert_formats_with(config, "input.ts", source, formatted);
    assert_formats_with(config, "input.ts", formatted, formatted);
}

#[test]
fn a_comment_that_ends_the_parentheses_of_an_extends_type_is_kept_once() {
    let source = "type A = Z extends B | (/* prettier-ignore */ C\n// c\n) ? 1 : 2;\n";
    let formatted = "type A = Z extends B | /* prettier-ignore */ C\n  ? // c\n    1\n  : 2;\n";
    assert_formats_with("{}", "input.ts", source, formatted);
    assert_formats_with("{}", "input.ts", formatted, formatted);
}

#[test]
fn comments_left_in_the_parentheses_of_the_last_member_print_once_and_in_order() {
    let source = "type A = keyof (Q | (R | S /* i */\n// k\n) /* j */);\n";
    let formatted = "type A = keyof (\n  Q | (R | S) /* i */\n  // k\n  /* j */\n);\n";
    assert_formats_with("{}", "input.ts", source, formatted);
    assert_formats_with("{}", "input.ts", formatted, formatted);
}

#[test]
fn comments_left_in_the_parentheses_of_an_earlier_member_print_once_and_in_order() {
    let source = "type A = (B extends D ? E : (F\n/* a */) /* b */) | G;\n";
    let formatted = "type A =\n  | (B extends D ? E : F)\n  /* a */ /* b */\n  | G;\n";
    assert_formats_with("{}", "input.ts", source, formatted);
    assert_formats_with("{}", "input.ts", formatted, formatted);
}

#[test]
fn a_union_after_an_ignored_cast_keeps_its_comment() {
    assert_matches_prettier(
        "input.ts",
        "let a = b as /* prettier-ignore */ any as /* k */ C   |   D;\n",
    );
}

#[test]
fn it_does_with_windows_line_endings() {
    let endings = SOURCE.trim_end().replace('\n', "\r\n");
    assert_matches_prettier("input.ts", &endings);
}

fn assert_formats_with(config: &str, name: &str, source: &str, expected: &str) {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let write = |path: &Path, text: &str| {
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    };
    std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    write(&dir.path().join(".prettierrc"), config);
    let path = dir.path().join(name);
    write(&path, source);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(dir.path())
        .env("RASP_NO_CACHE", "1")
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let actual = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(actual, expected);
}

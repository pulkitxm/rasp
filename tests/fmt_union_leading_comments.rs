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

const ON_THE_LINE_OF_THE_MEMBER: &str = "type A1 = X & (
  // c
  /* d */ B | C);
type A2 = X & (
  /* c */ B | C);
type A3 = (
  /* c */ B | C) & X;
type A4 = { a: 1 } & (
  // c
  /* d */ B | C);
type A5 = (
  /* c */ B | null)[];
type A6 = X | (
  /* c */ B | C);
type A7 = X | (
  // c
  /* d */ B | C);
";

const IN_THE_FIRST_MEMBER: &str = "type A1 = (
  /* c */ B | C) | X;
type A2 = (
  // c
  /* d */ B | C) | X;
type A3 = | (
  /* c */ { a: 1 } | null) | X;
type A4 = (
  /* c */ /* d */ B | C) | X;
let a5: ((
  /* c */ B | C) | X)[];
type A6 = (
  // c
  B | C) | X;
";

const TWO_ON_ONE_LINE: &str = "type A1 = X | (
  /* c */ /* d */ B | C);
type A2 = X | (
  // c
  /* d */ /* e */ B | C) | Y;
type A3 = X | (
  /* c */ /* d */
  /* e */ B | C);
type A4 = X | (
  /* c */ /* d */ B & C);
";

const BEHIND_AN_OPERAND_PARENTHESIS: &str = "type A1 = A extends B ? 1 :
// a
(/* b */ LONG);
type A2 = A extends B ?
/* a */
(/* b */ A // c
 | C) : 1;
type A3 = A extends
// a
(/* b */ LONG) ? 1 : 2;
type A4 = A extends B ? 1 :
// a
/* b */ LONG;
type A5 = A extends B ? 1 :
// a
(
/* b */ LONG);
type A6<U = /* a */ (
/* b */ A | B)> = U;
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
type A4 = Z | /** a */
  (// b
  A | B);
type A5 = Z | // a
  (// b
  /** c */
  A | B);
type A6 = Z | // a
  (/* b */
  /** c */
  | A | B);
type A7 = Z | (/* a */ A | B);
type A8 = C & (Z | (// a
  /* b */ A | B));
type A9 = [/* a */
  | (/*
   * b
   */ A | B), 1];
";

const MULTI_LINE: &str = "type A1 = /* a
 */ A | B;
type A2 = /* a
 */ LONG;
let x: /* a
 */ A | B;
let y: /* a
 */ LONG;
let z: // a
 | /* b
 */ (A | B);
function f(e: // a
 | /* b
 */ (A | B)): // c
 | /* d
 */ (A | B) {}
type A3 = X</* a
 */ A | B>;
type A4 = X |
 // a
 (// b
 A | B);
";

const AROUND_THE_PIPE: &str = "type A1 =
  | 'a' // first
  | // second
  'b'
  | 'c';
type A2 = Z // a
 | ( // b
 A | B);
type A3 = Z
// a
 | ( // @ts-ignore
 /* b */ A | B);
type A4 = Z // a
 | // b
 ( // c
 A | B);
type A5 = Z |
/* a */ /** @type {X} */ A;
type A6 = Z |
/* a */ /** @type {X} */ (A | B);
type A7 = Z | (/* a
 */ A | B);
";

const KEPT_PARENTHESES: &str = "type A1 = readonly (/* a
 */ string | number)[];
type A2 = (
 // a
 string | number)[];
type A3 = (/* a
 */ string | number)['a'];
type A4 = keyof (
 // a
 string | number);
type A5 = [...(
 /* a */
 string | number)];
type A6 = [(
 // a
 // b
 string | number)?];
type A7 = (
 // a
 | Row // b
 | null
)[];
type A9 = C & /** a */
(// b
A | B);
type A8 = C & (| (// a
{ a: 1 } | null));
";

const BEHIND_AN_OBJECT: &str = "type A1 = { a: 1 } & (| // a
 // @ts-ignore
 (B | C));
type A2 = { a: 1 } & ( // a
 | (
 // b
 B | C));
type A3 = X & { a: 1 } & (| // a
 (
 /* b
 */
 B | C));
";

const BEHIND_A_PARENTHESIS: &str = "type A1 = (A // a
) // b
 | C;
type A2 = (A & B // a
) // b
 | (B | C);
type A3 = (A // a
 ) /* b */ | C;
type A4 = Z | (A | null // a
);
type A5 = (| (A | B // a
) // b
)[];
";

const BEFORE_THE_LAST_PARENTHESIS: &str = "type A1 = (
  | A
  | null /* a
   */
)[];
type A2 = [
  (
    A | null /* a
     */
  )?,
];
type A3 = X extends
  | Z
  | (
      | A
      | null // a
    )
  ? /* b */
    1
  : 2;
type A4 = (
  | A
  | B /* a
   */
)[];
type A5 = (
  A | B /* a
   */ /* b */
)[\"a\"];
type A6 = (
  | A
  | null /* a
   */
)[];
type A7 = [
  (
    A | B /* a
     */ /* b */
  )?,
];
type A8 = (
  | A
  | B /* a
   */
)[];
type A9 = (A & B)[/* a
 */];
";

const BEHIND_A_UNION_WITHOUT_BRACKETS: &str = "type A1 = [...(A | null /* a
 */)];
type A2 = [...(| (A | null) /* a
 */)];
type A3 = [keyof (A | null /* a
 */)];
";

const ONE_MEMBER_AROUND: &str = "type A1 = (| (B | null))['a'];
type A10 = (| typeof a)['b'];
type A9 = (| (A | B) // a
)[];
type A2 = (& (B & C))['a'];
type A3 = (| (B extends C ? 1 : 2))['a'];
type A4 = (| (B extends C ? 1 : 2)) extends D ? 1 : 2;
type A5 = X extends (| (B extends C ? 1 : 2)) ? 1 : 2;
type A6 = (| (() => void)) extends D ? 1 : 2;
type A7 = (| (() => void))['a'];
type A8 = X[(| (B | null))];
";

const AROUND_THE_AND: &str = "type A1 = A // a
 & // @ts-ignore
(B | C);
type A2 = A // a
 & ( // b
 // c
 B | C);
";

const HUGGED: &str = "type A1 = A extends
 /* a */
 | /* b */ Foo | null ? 1 : 2;
type A2<U extends
 // a
 | /** @type {X} */ Foo | null> = 1;
";

const OPERATOR_FIRST: &str = "type A1 = C & /* a */
  (// b
  /* c */ | A | B);
type A2 = C & (// a
  /* b */ A | B);
type A3 = C & (/* a */
  /* b */ LONG) & D;
type A4 = C
// prettier-ignore
& (/* a */ A | B);
";

const COMMENT_BEHIND_A_MEMBER: &str = "type A1 = Z | (/* a */ A | B)
// b
 | Y;
type A2 = Z | /* a */ (A | B)
// b
 | Y;
type A3 = Z | /* a */ A
// b
 | Y;
";

const BEHIND_A_KEPT_PARENTHESIS: &str = "foo(a // x
) /* y */;
foo(a // x
) // y
;
x = foo(a // x
) /* y */ + b;
const f = (a // x
) /* y */ => a;
";

#[test]
fn a_comment_behind_a_member_lines_up_with_the_pipes() {
    assert_matches_prettier("behind.ts", COMMENT_BEHIND_A_MEMBER);
}

#[test]
fn a_comment_behind_a_kept_parenthesis_stays_on_its_line() {
    assert_matches_prettier("calls.js", BEHIND_A_KEPT_PARENTHESIS);
}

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
fn the_comments_in_the_parentheses_of_a_member_match_prettier() {
    assert_matches_prettier("members.ts", IN_UNION);
}

#[test]
fn the_comments_around_the_pipe_of_a_member_stay_apart() {
    assert_matches_prettier("around.ts", AROUND_THE_PIPE);
}

#[test]
fn the_comments_between_an_object_and_a_union_stay_apart() {
    assert_matches_prettier("object.ts", BEHIND_AN_OBJECT);
}

#[test]
fn a_type_in_a_union_of_one_member_keeps_the_parentheses_it_needs() {
    assert_matches_prettier("one_member.ts", ONE_MEMBER_AROUND);
}

#[test]
fn the_comments_behind_a_parenthesis_stay_apart() {
    assert_matches_prettier("behind.ts", BEHIND_A_PARENTHESIS);
}

#[test]
fn a_comment_before_the_last_parenthesis_of_a_union_changes_no_code() {
    let sources = [
        "type A1 = (A | null /* a\n */)[];\n",
        "type A2 = [(A | null /* a\n */\n)?];\n",
        "type A3 = X extends Z | (A | null // a\n\n/* b */\n) ? 1 : 2;\n",
        "type A4 = (| (A | B) /* a\n */)[];\n",
        "type A5 = (| (A | B /* a\n */) /* b */)['a'];\n",
        "type A6 = ((A | null) /* a\n */)[];\n",
        "type A7 = [((A | B /* a\n */) /* b */)?];\n",
        "type A8 = (& (A | B) /* a\n */)[];\n",
        "type A9 = (| (A & B) /* a\n */)[];\n",
    ];
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for source in [&sources.concat(), BEFORE_THE_LAST_PARENTHESIS] {
        let output = prettier::format_stdin(rasp, &["fmt"], "last.ts", source);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            BEFORE_THE_LAST_PARENTHESIS
        );
    }
}

#[test]
fn a_comment_leaves_the_parentheses_of_a_hugged_union_before_no_bracket() {
    assert_matches_prettier("rest.ts", BEHIND_A_UNION_WITHOUT_BRACKETS);
}

#[test]
fn the_comments_around_an_and_stay_apart() {
    let formatted = "type A1 = A & // a
  // @ts-ignore
  (B | C);
type A2 = A & // a
  // b
  // c
  (B | C);
";
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for source in [AROUND_THE_AND, formatted] {
        let output = prettier::format_stdin(rasp, &["fmt"], "and.ts", source);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
    }
}

#[test]
fn a_comment_leaves_the_parentheses_only_where_prettier_moves_it() {
    assert_matches_prettier("parentheses.ts", KEPT_PARENTHESES);
}

#[test]
fn the_comments_before_a_hugged_union_stay_before_it() {
    assert_matches_prettier("hugged.ts", HUGGED);
}

#[test]
fn a_comment_of_several_lines_stays_before_the_first_pipe() {
    assert_matches_prettier("multi_line.ts", &MULTI_LINE.replace("LONG", LONG));
}

#[test]
fn an_ignored_union_in_a_union_of_one_member_keeps_its_bar() {
    let source = "type E = | (/* a */\n  | // prettier-ignore\n  (| B));\n";
    let formatted = "type E =\n  /* a */\n  // prettier-ignore\n  B;\n";
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let output = prettier::format_stdin(rasp, &["fmt"], "suppressed.ts", source);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
}

#[test]
fn operators_at_the_start_of_the_line_keep_every_comment_once() {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let file = dir.path().join("operators.ts");
    let write = |path: &std::path::Path, text: &str| {
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    };
    std::fs::create_dir_all(dir.path().join(".git")).unwrap_or_else(|error| panic!("{error}"));
    write(
        &dir.path().join(".prettierrc"),
        r#"{ "experimentalOperatorPosition": "start" }"#,
    );
    write(&file, &OPERATOR_FIRST.replace("LONG", LONG));
    let format = || {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .current_dir(dir.path())
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(output.status.code(), Some(0));
        std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{error}"))
    };
    let formatted = format();
    for (comment, count) in [
        ("/* a */", 3),
        ("// prettier-ignore", 1),
        ("// a", 1),
        ("// b", 1),
        ("/* b */", 2),
        ("/* c */", 1),
    ] {
        assert_eq!(
            formatted.matches(comment).count(),
            count,
            "{comment} in {formatted}"
        );
    }
    assert!(formatted.contains("\n  & "), "{formatted}");
    assert_eq!(format(), formatted);
}

#[test]
fn windows_line_endings_and_a_byte_order_mark_change_nothing() {
    assert_matches_prettier("crlf.ts", &ALIASES.replace('\n', "\r\n"));
    assert_matches_prettier("bom.ts", &format!("\u{feff}{ALIASES}"));
}

#[test]
fn a_comment_before_the_first_union_of_a_union_stays_in_the_parentheses() {
    assert_matches_prettier("input.ts", IN_THE_FIRST_MEMBER);
}

#[test]
fn two_comments_on_one_line_go_before_the_parenthesis_together() {
    assert_matches_prettier("input.ts", TWO_ON_ONE_LINE);
}

#[test]
fn a_comment_on_the_line_of_the_first_member_stays_in_the_parentheses() {
    assert_matches_prettier("input.ts", ON_THE_LINE_OF_THE_MEMBER);
    assert_matches_prettier("crlf.ts", &ON_THE_LINE_OF_THE_MEMBER.replace('\n', "\r\n"));
}

#[test]
fn a_comment_behind_the_parenthesis_of_an_operand_stays_behind_the_pipe() {
    assert_matches_prettier(
        "input.ts",
        &BEHIND_AN_OPERAND_PARENTHESIS.replace("LONG", LONG),
    );
}

#[test]
fn a_comment_in_a_union_of_one_member_leads_that_member() {
    assert_matches_prettier(
        "input.ts",
        "type A1 = X | (|
// @ts-ignore
 A);
type A2 = X | (& // a
 A);
type A3 = X | (| /* a */ A);
type A4 = X | (|
/** a */
 A) | (&
// b
// c
 B);
type A5 = (|
// a
 A) | X;
",
    );
}

const IGNORED_SOLE_MEMBERS: &str = "type A1 = [C, (
  // prettier-ignore
  | D)?];
type A3 = X | (
// prettier-ignore
| Y);
type A4 = X & Y
// prettier-ignore
& (& Z);
type A2 = X | (
// prettier-ignore
| {a:   1});
type A7 =
  // prettier-ignore
  | { a:  1 };
type A8 = // prettier-ignore
  & { a:  1 };
type A9 =
  // prettier-ignore
  { a:  1 };
type B1 = [
  | B<  C>, // prettier-ignore
  D  |  E,
];
type B2 = Map<
  | Key<  1>, // prettier-ignore
  Value
>;
interface B3 extends X<| (F  |  G) // prettier-ignore
> { a:   D }
class B4 extends L<| B<  C> // prettier-ignore
> { a  =  1; }
type B5 = { [K in | (B  |  C) // prettier-ignore
]: D };
let b6: Array<| (B  |  C) // prettier-ignore
>;
type B7 = [D, | B<  C>, // prettier-ignore
];
let b9: G<
  | (
    | \"a\"  // one
    | \"bb\" // two
  ) // prettier-ignore
>;
type C1 = X extends | (B  extends  C ? 1 : 2) // prettier-ignore
? 1 : 2;
type B8 = `x${ | B /* prettier-ignore */
}y`;
";

const IGNORED_SOLE_MEMBERS_FORMATTED: &str = "type A1 = [
  C,
  // prettier-ignore
  D?,
];
type A3 =
  | X
  // prettier-ignore
  | (| Y);
type A4 = X &
  Y &
  // prettier-ignore
  (& Z);
type A2 =
  | X
  // prettier-ignore
  | (| {a:   1});
type A7 =
  // prettier-ignore
  { a:  1 };
type A8 =
  // prettier-ignore
  & { a:  1 };
type A9 =
  // prettier-ignore
  { a:  1 };
type B1 = [
  | B<  C>, // prettier-ignore
  D | E,
];
type B2 = Map<
  | Key<  1>, // prettier-ignore
  Value
>;
interface B3 extends X<
  | (F  |  G) // prettier-ignore
> {
  a: D;
}
class B4 extends L<
  | B<  C> // prettier-ignore
> {
  a = 1;
}
type B5 = {
  [
    K in | (B  |  C) // prettier-ignore
  ]: D;
};
let b6: Array<
  | (B  |  C) // prettier-ignore
>;
type B7 = [
  D,
  | B<  C>, // prettier-ignore
];
let b9: G<
  | (
    | \"a\"  // one
    | \"bb\" // two
  ) // prettier-ignore
>;
type C1 = X extends | (B  extends  C ? 1 : 2) // prettier-ignore
  ? 1
  : 2;
type B8 = `x${| B /* prettier-ignore */}y`;
";

#[test]
fn an_ignored_union_of_one_member_keeps_its_text() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for source in [IGNORED_SOLE_MEMBERS, IGNORED_SOLE_MEMBERS_FORMATTED] {
        let output = prettier::format_stdin(rasp, &["fmt"], "ignored.ts", source);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            IGNORED_SOLE_MEMBERS_FORMATTED
        );
    }
}

#[test]
fn an_ignore_comment_before_the_value_of_an_assignment_covers_it() {
    assert_matches_prettier(
        "ignored.ts",
        "const matrix =
  // prettier-ignore
  [ 1,0,
    0,1 ];
const row = // prettier-ignore
  { a:  1 };
table.rows =
  // prettier-ignore
  [ 1,   2];
",
    );
}

#[test]
fn a_comment_of_several_lines_in_an_ignored_member_is_printed_once() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let formatted = "type Rows =
  // prettier-ignore
  (Row & Cell)[/* one
  two */];
type Rest = /* prettier-ignore */ | (X | Y /* one
 two */) extends Y ? 1 : 2;
type Key = /* prettier-ignore */ (| (X & Y /* one
 two */))[\"k\"];
";
    let source = format!(
        "{}type Key = (/* prettier-ignore */ | (X & Y /* one\n two */))[\"k\"];\n",
        include_str!("fixtures/fuzz/comment-of-several-lines-in-ignored-member.ts")
    );
    for text in [source.as_str(), formatted] {
        let output = prettier::format_stdin(rasp, &["fmt"], "ignored.ts", text);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
    }
}

const AROUND_KEPT_PARENTHESES: &str = "type A = (A | B) /* c */[];
type B = (A | B) /* c */[\"x\"];
function f(a: (string | number) /* ids */[]) {}
type C = keyof /* c */ (A | B);
type D = keyof // c
  (A | B);
type E = [.../* c */ (A | B)];
type F = (/* c */ (A | B))[];
type G = keyof ( // c
  A | null
);
type H = A[ // c
  /* d */ \"a\"];
type I = (X | (Y | Z // c
// d
))[];
type J = (
  | X
  | (
      | Y
      | Z // c
      // d
    )
  // e
)[];
";

const MOVED_ON_THE_SECOND_RUN: &str = "type A = { items: ( // may be null
  Item | null
)[] };
type B = ( // c
  A | null
) & X;
type C = X | ( // c
  A | null
)[];
";

#[test]
fn a_comment_beside_a_kept_parenthesis_goes_where_prettier_puts_it() {
    assert_matches_prettier("beside.ts", AROUND_KEPT_PARENTHESES);
    assert_matches_prettier("beside.ts", &AROUND_KEPT_PARENTHESES.replace('\n', "\r\n"));
}

#[test]
fn a_line_comment_behind_the_parenthesis_of_a_nullable_type_leaves_it() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let formatted = "type A = {
  items: (Item | null)[]; // may be null
};
type B =
  // c
  (A | null) & X;
type C =
  | X // c
  | (A | null)[];
";
    let output = prettier::format_stdin(rasp, &["fmt"], "null.ts", MOVED_ON_THE_SECOND_RUN);
    assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
    assert_matches_prettier("null.ts", formatted);
}

#[test]
fn a_comment_left_in_the_last_member_is_printed_before_the_bracket() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let formatted = "type T = (
  | X
  | (
      | Y
      | Z // c
    )
  /* d */ /* e */
)[];
type K = (
  | X
  | (
      | Y
      | Z // c
    )
  // d
  // e
)[\"k\"];
";
    let source = include_str!("fixtures/fuzz/comment-in-last-member-parentheses-before-bracket.ts");
    for text in [source, formatted] {
        let output = prettier::format_stdin(rasp, &["fmt"], "bracket.ts", text);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
    }
}

#[test]
fn a_function_type_behind_a_lone_pipe_prints_without_the_pipe() {
    assert_matches_prettier(
        "function.ts",
        include_str!("fixtures/fuzz/function-type-behind-a-lone-pipe.ts"),
    );
}

#[test]
fn an_ignored_type_of_several_lines_keeps_its_text_before_a_bracket_or_question_mark() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let source = include_str!("fixtures/fuzz/ignored-type-of-several-lines-in-tuple.ts");
    let formatted = "type A = [((X | Y /* c
 d */) // prettier-ignore
)?];
type B = (| /* prettier-ignore */ (X | Y) /* c
 d */)[];
";
    for text in [source, formatted] {
        let output = prettier::format_stdin(rasp, &["fmt"], "ignored.ts", text);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
    }
}

#[test]
fn a_comment_in_the_text_of_an_ignored_single_member_is_printed_once() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for (source, formatted) in [
        (
            include_str!("fixtures/fuzz/comment-before-ignored-single-member.ts"),
            "type T = A | & // b\n B; // prettier-ignore\n",
        ),
        (
            include_str!("fixtures/fuzz/comment-lines-before-ignored-single-member.ts"),
            "type T = B | (|\n // c5\n X); // prettier-ignore\n",
        ),
        (
            "type T = B | (|\n/* c5 */\n X /* prettier-ignore */\n);\n",
            "type T = B | (|\n/* c5 */\n X) /* prettier-ignore */;\n",
        ),
    ] {
        for text in [source, formatted] {
            let output = prettier::format_stdin(rasp, &["fmt"], "ignored.ts", text);
            assert_eq!(output.status.code(), Some(0));
            assert_eq!(String::from_utf8_lossy(&output.stdout), formatted);
        }
    }
}

#[test]
fn a_type_tag_comment_on_the_line_of_the_pipe_stays_with_its_member() {
    for source in [
        include_str!("fixtures/fuzz/type-tag-comment-before-single-member.ts"),
        "type Z = A | /** @type {c} */\nB;\n",
        "type Z = A | (/** @type {c} */\nB);\n",
        "type Z = A | /** @type {c} */\nB | C;\n",
        "type Z = A | (& /** @type {c} */\nB);\n",
    ] {
        assert_matches_prettier("tag.ts", source);
    }
}

#[test]
fn the_comments_around_a_parenthesis_in_a_template_type_stay_in_order() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    let source = include_str!("fixtures/fuzz/comments-around-parenthesis-in-template-type.ts");
    let output = prettier::format_stdin(rasp, &["fmt"], "template.ts", source);
    assert_eq!(output.status.code(), Some(0));
    let formatted = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(
        formatted,
        "type T = `a${A &\n  (\n    B | C /*c*/\n  )\n//e\n/* d */\n}b${D}`;\n"
    );
    let again = prettier::format_stdin(rasp, &["fmt"], "template.ts", &formatted);
    assert_eq!(String::from_utf8_lossy(&again.stdout), formatted);
}

#[test]
fn comments_that_leave_the_parentheses_of_an_operand_are_printed_once() {
    for source in [
        include_str!("fixtures/fuzz/form-feed-behind-comment-in-operand-parentheses.ts"),
        "type A = C & (//x\n/** @type {X} */ A | B);\n",
        "type A = C & (/* a\nb */ /** @type {X} */ A | B);\n",
        "type A = C | (// x\n/** @type {X} */ A | B);\n",
        "type A = C & (// x\n/** j */ A | B);\n",
        "type A = C | (\n/* a */\u{a0}/* b */ A | B);\n",
        "type A = C | (\n/* a */\u{b}/* b */ A | B);\n",
    ] {
        assert_matches_prettier("operand.ts", source);
    }
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for (source, expected) in [
        (
            include_str!("fixtures/fuzz/type-tag-comment-behind-comment-in-operand-parentheses.ts"),
            "type A = C /* a */ & /** @type {X} */ (A | B);\n",
        ),
        (
            "type A = C | (/* a */ /** @type {X} */ A | B);\n",
            "type A = C /* a */ | /** @type {X} */ (A | B);\n",
        ),
        (
            "type A = C & /* a */ (/* b */ /** @type {X} */ A | B);\n",
            "type A = C /* a */ /* b */ & /** @type {X} */ (A | B);\n",
        ),
    ] {
        let output = prettier::format_stdin(rasp, &["fmt"], "operand.ts", source);
        assert_eq!(output.status.code(), Some(0), "{source}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        let again = prettier::format_stdin(rasp, &["fmt"], "operand.ts", expected);
        assert_eq!(String::from_utf8_lossy(&again.stdout), expected);
    }
}

#[test]
fn comments_in_an_ignored_type_of_one_member_are_printed_once() {
    let rasp = std::path::Path::new(env!("CARGO_BIN_EXE_rasp"));
    for (source, expected) in [
        (
            include_str!("fixtures/fuzz/comment-before-ignored-one-member-intersection.ts"),
            "type T =\n  | A\n  | &/*k1000k*///\n B; //prettier-ignore\n",
        ),
        (
            "type T = A | &(&\n//k\n B//prettier-ignore\n) | C;\n",
            "type T =\n  | A\n  | &\n//k\n B //prettier-ignore\n  | C;\n",
        ),
        (
            "type T = X & (& //k\n (A|B)//prettier-ignore\n);\n",
            "type T = X &\n  (& //k\n (A|B)); //prettier-ignore\n",
        ),
    ] {
        let output = prettier::format_stdin(rasp, &["fmt"], "ignored.ts", source);
        assert_eq!(output.status.code(), Some(0), "{source}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        let again = prettier::format_stdin(rasp, &["fmt"], "ignored.ts", expected);
        assert_eq!(String::from_utf8_lossy(&again.stdout), expected);
    }
}

const IN_THE_PARENTHESES_OF_THE_LAST_MEMBER: &str = "type A1 = (A | (B | C // 1
/* 2 */)
// 4
)[];
type A2 = (A | (B | C // 1
/* 2 */))[\"a\"];
type A3 = (A | (B | C /* 1 */) /* 2 */)[];
";

#[test]
fn a_comment_left_by_the_last_member_is_printed_before_the_ones_behind_it() {
    assert_matches_prettier("input.ts", IN_THE_PARENTHESES_OF_THE_LAST_MEMBER);
}

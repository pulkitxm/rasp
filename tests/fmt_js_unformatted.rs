#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const BLANK_LINES: &str = "'use strict'

;
call(first
,
second
, third);
call(first,

second);
call(first

, second);
call(first, // é

second);
statement() /* 日本 */

;
if (a) statement()

;
type A = B

;
let x = 1

;
class C {
  a() {} /* c */

  b() {}
  ;

  c = 1

  ;
  d() {}
  [k: string]: any

  ;
  e(): void

  ;
  f(): void
}
while (a)

;
for (;;)

;
if (a) b(); else

;
a:

;
declare module 'a'

;
export declare module 'b'

;
type T = [a

, b,

c];
o = { a

, b, c

:1, d: 2 /* d */,

e };
l = [a

, b,

, c

, d];
[aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa,

...bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb] = d;
n = [1000

, 2000,

3000, 4000];
function f(a

, b,

c) {}
switch (a) { case 1: b()

;
case 2:

case 3: }
interface I { a: 1

; b: 2;

c: 3 }
";

const DIRECTIVES_ONLY: &str = "'use strict'

;
";

const DIRECTIVES_IN_A_FUNCTION: &str = "function f() { 'use strict'

}
function g() { 'use strict'

a() }
";

const NARROW_MEMBERS: &str = "class A extends B {
  #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa = 1;
  a(b) {
    if (this.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) {}
    call(this.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, b);
    call(b.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, b);
    call(b.#aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, b);
    call(super.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, b);
    this.a = this.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa;
    const c = this.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa;
    new this.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa();
    return this.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa;
  }
}
";

const COMMENTS_BEHIND_SEMICOLONS: &str = "const a = 1
;// trailing
b()

;// also trailing
c() ;/* block */
/* next */
d()
  ;/* last */
";

const COMMENTS_ON_BOTH_SIDES_OF_PUNCTUATION: &str = "foo() // a
;// b
bar()
foo(a // a
, // b
 b // c
, /* d */ d) // e
foo(); /** a */ /** @type {b} */
const x = 1
type A = number[ /* a */ ]
type B = string[ // b
]
type C = A[
 /* a
 */ ]
type D = A[ // b
 /* a
 */ ]
";

const COMMENTS_BEHIND_KEYS: &str = "o = { a // a
: 1, b: // b
 2, [ // c
 c ]: 3, [d // d
 ]: 4, e: (5 // e
 ), f: /* f */
 6, g:
 // g
 7, h // h
 : // i
 8, i: { j: // é
 9 }, n: /** @type {x} */
 (13), o: function() {} // o
 };
({ a: // a
 b, c: // b
 [d], e = // c
 1 } = f);
const { a: // a
 b, c: // b
 [d], e = // c
 1 } = f;
";

const COMMENTS_AROUND_SPECIFIERS: &str = "import { a } /* c */ from 'b';
import { b } // c
from 'b';
import { c } from // c
'b';
import { d }
// c
from 'b';
import { e } from
// é
'b';
import f from // c
 'b';
import {} from // c
 'b';
import x, { g } /* c */ from /* d */ 'b';
import { h, i /* c */ } /* d */ from 'b';
export { a } /* c */ from 'b';
export { b } from // c
 'b';
export { c } /* c */ ;
export { d /* c */, /* d */ e /* e */ } from /* f */ 'b' /* g */;
export * as /* c */ f /* e */ from // f
 'b';
";

const COMMENTS_IN_MEMBERS: &str = "f(ellipse, vec // é
.x);
b // b
.x.y;
a.b // c
.c();
a. // d
b;
a // e
[b];
if (this // f
.options.radius) {}
x(y() // g
.b.c);
";

const COMMENTS_IN_ARGUMENTS: &str = "require('x' // a
);
require('x' /* b */);
require('x', // c
 b);
require('x', /* d */ b);
require(['a'], // e
 function () {});
new Error( // f
 'x');
new Error // g
('x');
new Error( // h
 );
new Foo /* a */ (b);
new Foo.Bar /* a */ (b);
new (foo()) /* a */ (b);
require('aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' /* d */, b);
new Error( // i
 'x', // é
 function() { a });
new (foo( // j
 1))( // k
 2);
";

const COMMENTS_BEFORE_THE_LAST_ARGUMENT: &str = "g(a,
 // @ts-expect-error é
 async (_, res) => { return false; });
a(b,
// c
() => { c });
f('x',
/** j */
() => {});
a(b,
// c
{ c });
f(a,
// j
[b, c]);
f(a, // j
{ b, c });
f(a, /* j */ { b, c });
g(a
// é
, { b });
g(a
// d
, function () { b });
f(a, // e
// d
{ b });
f(a, /** @type {T} */ (b),

 c);
f(/** @type {T} */ (b/* d, e */

), c);
";

const COMMENTS_IN_UNIONS: &str = "let x: (
 | 'a' // one
 | 'b' // two é
)[] = [];
type C = (A | B // c
)[];
type D = (() => a // c
)[];
type E = (A | B /* é */)[];
type F = (A | B /* a */)['a'];
type G = (A | B /* a */ /* b */)[];
type H = (A | B /* a */) & C;
type I = (A | B) /* a
 */ [];
";

const COMMENTS_BEFORE_A_SEMICOLON: &str = "if (a) b
// c
;
// é
else c
if (a) b
// c
;
else c
if (a) b // c
;
// d
else c
for (a of b) c
// c
;
// d
d
S;/**
 *//**
 * @type x
 * */b;
";

const SUPPRESSED_BODY: &str = "if (a) b(  ) /* é */; // prettier-ignore
else c();
";

const COMMENTS_AT_THE_END_OF_TAGS: &str = "a = <b><c / // é
></b>;
a = <b><c d / // e
></b>;
a = <c / /* f */ >;
a = <b><c // g
>h</c /* i */ ></b>;
";

const COMMENTS_AROUND_LOOP_BODIES: &str = "while (a) // q
; // é
for (;;) // q
; // c
do b
// c
;
// d
while (c)
do { b }
// c
while (c)
do b; /* c */ while (c)
";

const TYPE_CASTS_IN_CONDITIONALS: &str = "a = b ? c : /** @type {É} */ (
  /** @type {unknown} */ (d)
);
a = b ? /** @type {T} */ (
  /** @type {unknown} */ (c)
) : d;
a = b ? c : /** @type {T} */ (
  // c
  (d)
);
a = b /* c */ ? c /* d */ : /** @type {T} */ (
  d
);
";

const COMMENTS_BEHIND_TYPE_ALIASES: &str = "type A = B
/* o */;

type C = D
// é
;

type E = F

/* o */;

b
";

const COMMENTS_OF_SEVERAL_LINES_IN_UNIONS: &str = "type A = (
  | A
  | B /* two
   */
)[];
interface I {
  a: (
    | A
    | B /* é
     */
  )[];
}
";

const SUPPRESSION_BEHIND_KEYS: &str = "a = {
  b: // prettier-ignore
    [1,2,   3],
  c,
};
({
  b: // prettier-ignore
    [a,   c],
  c,
} = d);
";

const COMMENTS_BEHIND_A_MOVED_SEMICOLON: &str = "foo() // a
; /* b */ /* c */
bar();
";

const COMMENTS_ON_BOTH_SIDES_OF_A_BRACKET: &str = "type M = {
  [
    K in U // c
  ]: // d
  [];
};
";

const COMMENTS_THAT_PRETTIER_MERGES: &str = "interface A { a? // one
: B; /**
 * two
 */
 b: C // three
; // four
}
";

const COMMENT_IN_ARRAY_TYPE: &str = "type A = number[ /* one
two */ ] | string
";

const SHORT_CHAINS: &str = "res.status(401).json({ aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: 1, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: 2 });
const a = { b: jest.fn().mockReturnValue({ aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: () => 1, bbbbbbbbbbbbbbbbbbbb: 2 }) };
this.a(1).json({ aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: 1, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: 2 });
res.status(401).json({
 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: 1, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: 2 });
";

fn prettier() -> PathBuf {
    if let Some(path) = std::env::var_os("RASP_PARITY_PRETTIER") {
        return PathBuf::from(path);
    }
    let names: &[&str] = if cfg!(windows) {
        &["prettier.cmd", "prettier.exe"]
    } else {
        &["prettier"]
    };
    std::env::var_os("PATH")
        .map_or_default(|paths| {
            std::env::split_paths(&paths)
                .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
                .collect::<Vec<_>>()
        })
        .into_iter()
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("prettier must be installed to run the parity tests"))
}

fn run(program: &Path, prefix: &[&str], options: &str, name: &str, text: &str) -> Output {
    let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(root.join(".prettierrc"), options).unwrap_or_else(|error| panic!("{error}"));
    let mut child = Command::new(program)
        .args(prefix)
        .args(["--stdin-filepath", name])
        .current_dir(root)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
    child
        .stdin
        .take()
        .unwrap_or_else(|| panic!("no stdin"))
        .write_all(text.as_bytes())
        .unwrap_or_else(|error| panic!("{error}"));
    child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("{error}"))
}

fn format_stdin(program: &Path, prefix: &[&str], options: &str, name: &str, text: &str) -> String {
    let output = run(program, prefix, options, name, text);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{} refused {name}: {}",
        program.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn assert_same(options: &str, name: &str, text: &str) {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let expected = format_stdin(&prettier(), &[], options, name, text);
    let actual = format_stdin(rasp, &["fmt"], options, name, text);
    assert_eq!(actual, expected, "{name} with {options}");
    let again = format_stdin(rasp, &["fmt"], options, name, &actual);
    assert_eq!(
        again, actual,
        "{name} with {options} changes on a second run"
    );
}

fn assert_matches_prettier(name: &str, text: &str) {
    for options in [
        r#"{"endOfLine":"auto"}"#,
        r#"{"endOfLine":"auto","printWidth":40,"semi":false}"#,
    ] {
        assert_same(options, name, text);
        assert_same(options, name, &text.replace('\n', "\r\n"));
        assert_same(options, name, &format!("\u{feff}{}", text.trim_end()));
    }
}

#[test]
fn only_a_blank_line_after_a_node_stays_a_blank_line() {
    assert_matches_prettier("blank.ts", BLANK_LINES);
}

#[test]
fn a_blank_line_after_the_last_directive_needs_a_statement() {
    assert_matches_prettier("directive.js", DIRECTIVES_ONLY);
    assert_matches_prettier("directives.js", DIRECTIVES_IN_A_FUNCTION);
}

#[test]
fn many_short_arrays_without_a_trailing_comma_take_linear_time() {
    let text = "x[i] = [a];\ntype T = [a];\n".repeat(20_000);
    let start = std::time::Instant::now();
    let output = format_stdin(
        Path::new(env!("CARGO_BIN_EXE_rasp")),
        &["fmt"],
        "{}",
        "arrays.ts",
        &text,
    );
    assert_eq!(output, text);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_member_of_this_breaks_before_the_dot() {
    assert_matches_prettier("members.ts", NARROW_MEMBERS);
}

#[test]
fn a_comment_behind_a_semicolon_stays_on_its_line() {
    assert_matches_prettier("semicolons.ts", COMMENTS_BEHIND_SEMICOLONS);
}

#[test]
fn comments_on_both_sides_of_punctuation_stay_apart() {
    assert_matches_prettier("punctuation.ts", COMMENTS_ON_BOTH_SIDES_OF_PUNCTUATION);
}

#[test]
fn a_comment_at_the_end_of_a_line_behind_a_key_goes_above_the_property() {
    assert_matches_prettier("keys.js", COMMENTS_BEHIND_KEYS);
}

#[test]
fn a_comment_behind_the_braces_of_an_import_stays_with_the_last_name() {
    assert_matches_prettier("specifiers.ts", COMMENTS_AROUND_SPECIFIERS);
}

#[test]
fn a_property_follows_a_line_comment_on_the_next_line() {
    assert_matches_prettier("members.js", COMMENTS_IN_MEMBERS);
}

#[test]
fn a_comment_in_the_arguments_stays_with_its_argument() {
    assert_matches_prettier("arguments.js", COMMENTS_IN_ARGUMENTS);
}

#[test]
fn a_comment_on_its_own_line_stays_in_front_of_the_last_argument() {
    assert_matches_prettier("last_argument.js", COMMENTS_BEFORE_THE_LAST_ARGUMENT);
}

#[test]
fn a_comment_behind_the_last_type_of_a_union_stays_in_the_parentheses() {
    assert_matches_prettier("unions.ts", COMMENTS_IN_UNIONS);
}

#[test]
fn comments_behind_a_moved_semicolon_keep_their_order() {
    assert_matches_prettier("order.js", COMMENTS_BEHIND_A_MOVED_SEMICOLON);
}

#[test]
fn comments_on_both_sides_of_a_bracket_stay_on_their_side() {
    assert_formats_to(
        "mapped.ts",
        COMMENTS_ON_BOTH_SIDES_OF_A_BRACKET,
        COMMENTS_ON_BOTH_SIDES_OF_A_BRACKET,
    );
}

#[test]
fn a_comment_of_several_lines_stays_in_the_parentheses_of_a_union() {
    assert_matches_prettier("lines.ts", COMMENTS_OF_SEVERAL_LINES_IN_UNIONS);
}

#[test]
fn a_suppression_behind_a_key_keeps_the_value() {
    assert_matches_prettier("keys.js", SUPPRESSION_BEHIND_KEYS);
}

#[test]
fn every_comment_before_a_semicolon_prints_once() {
    assert_matches_prettier("semicolons.js", COMMENTS_BEFORE_A_SEMICOLON);
    assert_matches_prettier("loops.js", COMMENTS_AROUND_LOOP_BODIES);
}

#[test]
fn a_comment_before_the_semicolon_of_a_suppressed_body_prints() {
    assert_matches_prettier("suppressed.js", SUPPRESSED_BODY);
}

#[test]
fn a_comment_at_the_end_of_a_tag_does_not_become_text() {
    assert_matches_prettier("tags.jsx", COMMENTS_AT_THE_END_OF_TAGS);
    assert_matches_prettier("closing.jsx", "a = <b>c</b // d\n>;\n");
    assert_formats_to(
        "text.jsx",
        "a = <b><c>é</c\n/* d */\n>e</b>;\n",
        "a = (\n  <b>\n    <c>é</c\n    /* d */\n    >e\n  </b>\n);\n",
    );
}

#[test]
fn a_comment_for_bundlers_stays_with_its_value() {
    assert_formats_to(
        "pure.js",
        "a = {\n  b: /* #__PURE__ */\n    c(),\n  d: /*#__NO_SIDE_EFFECTS__*/\n    function () {},\n};\n",
        "a = {\n  b: /* #__PURE__ */ c(),\n  d: /*#__NO_SIDE_EFFECTS__*/ function () {},\n};\n",
    );
}

#[test]
fn a_comment_of_several_lines_does_not_end_a_type() {
    for (name, text) in [
        (
            "index.ts",
            "type A = B[\"c\"][/** d\n */ /** @type {E} */ \"f\"];\n",
        ),
        (
            "union.ts",
            "type A = (B | C)[/* d\n */ /* é */ /** @type {E} */ \"f\"];\n",
        ),
        (
            "before.ts",
            "type A = B /* c */[/** d\n */ /** @type {E} */ \"f\"];\n",
        ),
        ("line.ts", "type A = B[/* d\n */\nc];\n"),
        (
            "is.ts",
            "function a(b): b is /** c */ /** d\n */ /** @type {E} */ F {}\n",
        ),
        (
            "extends.ts",
            "type A = B extends /** c\n */ /** @type {D} */ E\n  ? F\n  : G;\n",
        ),
    ] {
        assert_formats_to(name, text, text);
    }
}

#[test]
fn a_comment_in_a_suppressed_type_cast_prints_once() {
    assert_formats_to(
        "suppressed.js",
        "a = /** @type {B} */ (// prettier-ignore\nc   = d // é\n);\n",
        "a = /** @type {B} */ (// prettier-ignore\nc   = d // é\n);\n",
    );
}

const COMMENT_THAT_MOVES_AHEAD_OF_AN_OPTIONAL_MARK: &str =
    "type H<T> = T extends [...(infer U)[], (infer V /* a\n b */ )?] ? U : never;\n";

#[test]
fn a_comment_behind_static_stays_in_front_of_the_member_name() {
    for (name, text, expected) in [
        (
            "static.ts",
            "class A { static/* a\n b */ readonly c = 1 }\n",
            "class A {\n  static /* a\n b */ readonly c = 1;\n}\n",
        ),
        (
            "async.ts",
            "class A { private static /* é */ /* a\r\n b */ async c() {} }\r\n",
            "class A {\r\n  private static /* é */ /* a\r\n b */ async c() {}\r\n}\r\n",
        ),
        (
            "array.ts",
            "type A = (keyof B /* a\n b */)[\"c\"]",
            "type A = (keyof B)[/* a\n b */ \"c\"];\n",
        ),
        (
            "line.ts",
            "class A { static // é\n/* a */\nreadonly c = 1 }\n",
            "class A {\n  static // é\n  /* a */\n  readonly c = 1;\n}\n",
        ),
    ] {
        assert_formats_to(name, text, expected);
    }
}

#[test]
fn a_file_stays_as_it_is_when_a_moved_comment_would_split_a_member() {
    for text in [
        COMMENT_THAT_MOVES_AHEAD_OF_AN_OPTIONAL_MARK.to_owned(),
        COMMENT_THAT_MOVES_AHEAD_OF_AN_OPTIONAL_MARK.replace('\n', "\r\n"),
    ] {
        let output = run(
            Path::new(env!("CARGO_BIN_EXE_rasp")),
            &["fmt"],
            "{}",
            "optional.ts",
            &text,
        );
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{text}");
        assert!(output.stdout.is_empty(), "{text}");
        assert!(
            errors.contains("moving the comment would change the code"),
            "{text}: {errors}"
        );
    }
}

#[test]
fn a_type_cast_of_a_called_function_takes_a_second_cast() {
    assert_matches_prettier(
        "called.js",
        "/** @type {T} */ (function () {}) /** @type {x} */ ();\n",
    );
}

#[test]
fn an_empty_line_before_a_comment_in_parentheses_stays() {
    assert_matches_prettier("parentheses.js", "x = (\n  a\n\n  // é\n)\nz;\n");
}

#[test]
fn a_type_cast_in_a_conditional_keeps_its_parentheses() {
    assert_matches_prettier("casts.js", TYPE_CASTS_IN_CONDITIONALS);
}

#[test]
fn a_comment_before_the_semicolon_of_a_type_alias_brings_no_blank_line() {
    assert_matches_prettier("aliases.ts", COMMENTS_BEHIND_TYPE_ALIASES);
}

fn assert_formats_to(name: &str, text: &str, expected: &str) {
    let options = r#"{"endOfLine":"auto"}"#;
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    for source in [text, expected] {
        assert_eq!(
            format_stdin(rasp, &["fmt"], options, name, source),
            expected,
            "{name}"
        );
    }
    assert_ne!(
        format_stdin(&prettier(), &[], options, name, text),
        expected,
        "{name}: Prettier prints this now"
    );
}

#[test]
fn a_line_comment_is_not_printed_into_a_block_comment() {
    assert_formats_to(
        "merged.ts",
        COMMENTS_THAT_PRETTIER_MERGES,
        "interface A {
  a?: B; // one
  /**
   * two
   */
  b: C; // three
  // four
}
",
    );
}

#[test]
fn a_comment_of_several_lines_stays_in_an_array_type() {
    assert_formats_to(
        "array.ts",
        COMMENT_IN_ARRAY_TYPE,
        "type A =
  | number[/* one
two */]
  | string;
",
    );
}

#[test]
fn a_chain_of_two_calls_prints_as_in_the_second_run_of_prettier() {
    let options = r#"{"endOfLine":"auto"}"#;
    let first = format_stdin(&prettier(), &[], options, "chain.ts", SHORT_CHAINS);
    let second = format_stdin(&prettier(), &[], options, "chain.ts", &first);
    assert_ne!(first, second, "Prettier settles in one run now");
    for source in [SHORT_CHAINS, &first, &second] {
        let actual = format_stdin(
            Path::new(env!("CARGO_BIN_EXE_rasp")),
            &["fmt"],
            options,
            "chain.ts",
            source,
        );
        assert_eq!(actual, second);
    }
}

#[test]
fn a_comment_beside_the_equals_of_an_attribute_stays_in_the_tag() {
    for (name, text, expected) in [
        (
            "value.jsx",
            "x = <p>\n  <b a= // é\n    \"v\">t</b>\n</p>;\n",
            "x = (\n  <p>\n    <b\n      a=\"v\" // é\n    >\n      t\n    </b>\n  </p>\n);\n",
        ),
        (
            "name.tsx",
            "x = <p>\n  <b a // c\n    =\"v\">t</b>\n</p>;\n",
            "x = (\n  <p>\n    <b\n      a=\"v\" // c\n    >\n      t\n    </b>\n  </p>\n);\n",
        ),
        (
            "closed.jsx",
            "x = <p>\n  <b a= // c\n    \"v\" />\n  <i />\n</p>;\n",
            "x = (\n  <p>\n    <b\n      a=\"v\" // c\n    />\n    <i />\n  </p>\n);\n",
        ),
    ] {
        assert_formats_to(name, text, expected);
    }
}

#[test]
fn a_comment_behind_the_equals_stays_in_a_tag_that_keeps_its_bracket_on_the_line() {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let options = r#"{"bracketSameLine":true}"#;
    for (text, expected) in [
        (
            "x = <p>\n  <b a= // é\n    \"v\">t</b>\n</p>;\n",
            "x = (\n  <p>\n    <b\n      a=\"v\" // é\n    >\n      t\n    </b>\n  </p>\n);\n",
        ),
        (
            "x = <p>\n  <b z=\"1\" a= // é\n    \"v\">t</b>\n</p>;\n",
            "x = (\n  <p>\n    <b\n      z=\"1\"\n      a=\"v\" // é\n    >\n      t\n    </b>\n  </p>\n);\n",
        ),
    ] {
        for source in [text, expected] {
            assert_eq!(
                format_stdin(rasp, &["fmt"], options, "a.jsx", source),
                expected
            );
        }
    }
}

#[test]
fn a_block_comment_stays_in_front_of_the_semicolon_of_a_type_alias() {
    assert_matches_prettier(
        "blocks.ts",
        "type A = B /* é */\n;\ntype C = | D | E /* c */\n;\ntype F = () => void /* c */ // d\n;\ntype G = H<I> /* c */ /* d */\n;\ntype J = K /* c */\n\n;\ntype L = M /* c */;\ntype N = O /* c */\n// e\n;\ntype P = Q\n/* c */\n;\ntype R = S /* c */; // e\ntype T = (U /* c */)\n;\nx;\nexport type V = W /* c */;\nexport declare type X = Y /* c */\n;\nnamespace N {\n  type Z = B /* c */;\n  export type C = D /* c */;\n}\n",
    );
}

#[test]
fn a_comment_in_front_of_an_argument_list_makes_no_type_cast() {
    for name in ["a.js", "a.jsx"] {
        for text in [
            "new foo /** @type {T} */({ b });\n",
            "new foo /** @type {T} */(b);\n",
            "new foo /** @type {T} */(a, b);\n",
            "foo /** @type {T} */({ b });\n",
            "a.b().c /** @type {T} */({ b }).d().e().f();\n",
            "x = /** @type {T} */ (foo /** @type {U} */({ b }));\n",
            "a[0] /** @type {T} */(b);\n",
            "a[0] /** @type {T} */((a, b));\n",
            "a.b[c] /** @type {T} */(d);\n",
            "a.b().c[0] /** @type {T} */({ b }).d().e();\n",
            "import /** @type {T} */(b);\n",
        ] {
            assert_formats_to(name, text, text);
            let crlf = text.replace('\n', "\r\n");
            assert_formats_to(name, &crlf, &crlf);
        }
    }
}

#[test]
fn a_comment_inside_the_name_of_a_tag_does_not_become_text() {
    for (text, expected) in [
        (
            "x = <a.// é\nb></a.b>;\n",
            "x = (\n  <a.// é\nb></a.b>\n);\n",
        ),
        (
            "x = <a.b></a.// é\nb>;\n",
            "x = (\n  <a.b></a.// é\nb>\n);\n",
        ),
        (
            "x = <b // é\n <T>></b>;\n",
            "x = (\n  <b // é\n <T>></b>\n);\n",
        ),
    ] {
        assert_formats_to("a.tsx", text, expected);
    }
    assert_matches_prettier(
        "names.tsx",
        "x = <a./* é */b></a.b>;\ny = <a:/* é */b />;\nz = <b /* é */ <T>></b>;\nw = <a./* é\n f */b></a.b>;\n",
    );
}

#[test]
fn a_new_without_parentheses_keeps_the_casts_behind_it() {
    for (text, expected) in [
        (
            "f(new Date, /** @type {é} */ (x));\n",
            "f(new Date(), /** @type {é} */ (x));\n",
        ),
        (
            "const a = new Foo;\n/** @type {T} */ (x).y();\n",
            "const a = new Foo();\n/** @type {T} */ (x).y();\n",
        ),
        (
            "x = c ? new Foo : /** @type {T} */ (b);\n",
            "x = c ? new Foo() : /** @type {T} */ (b);\n",
        ),
        (
            "x = [new Foo, /** @type {T} */ (b)];\n",
            "x = [new Foo(), /** @type {T} */ (b)];\n",
        ),
    ] {
        for source in [text, expected] {
            let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
            assert_eq!(format_stdin(rasp, &["fmt"], "{}", "a.js", source), expected);
        }
    }
    assert_matches_prettier("import.js", "const a = await import(/** @type {T} */ b);\n");
}

#[test]
fn a_comment_of_several_lines_stays_inside_double_parentheses() {
    for (text, expected) in [
        (
            "type A = ((B | C) /* é\n f */)[];\n",
            "type A = (\n  | B\n  | C /* é\n f */\n)[];\n",
        ),
        (
            "type A = ((B | C) /* é\n f */)[\"k\"];\n",
            "type A = (\n  | B\n  | C /* é\n f */\n)[\"k\"];\n",
        ),
    ] {
        assert_formats_to("a.ts", text, expected);
    }
}

#[test]
fn an_argument_list_behind_a_computed_member_keeps_its_comment_in_front() {
    for (text, expected) in [
        (
            "a[0] /** @type {é} */(a && b || c);\n",
            "a[0] /** @type {é} */(((a && b) || c));\n",
        ),
        (
            "foo?./** @type {T} */(b);\n",
            "foo?. /** @type {T} */(b);\n",
        ),
        (
            "import /** @type {T} */(a && b || c);\n",
            "import /** @type {T} */(((a && b) || c));\n",
        ),
    ] {
        assert_formats_to("a.js", text, expected);
    }
}

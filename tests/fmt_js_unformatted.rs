#![cfg(feature = "js")]

#[path = "support/prettier_options.rs"]
mod prettier_options;
#[path = "support/work.rs"]
mod work;

use prettier_options::{
    assert_formats_to, assert_matches_prettier, assert_same, format_stdin, prettier, run,
};
use std::path::Path;
use std::process::Command;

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
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".git")).unwrap();
    let path = project.path().join("arrays.ts");
    std::fs::write(&path, &text).unwrap();
    let output = work::output(
        20,
        Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--no-cache", "arrays.ts"])
            .current_dir(project.path()),
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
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
    assert_matches_prettier(
        "suppressed.js",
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
    assert_formats_to(
        "a.ts",
        "type A = ((B | C) /* é\n f */)[];\n",
        "type A = (\n  | B\n  | C /* é\n f */\n)[];\n",
    );
    assert_matches_prettier("a.ts", "type A = ((B | C) /* é\n f */)[\"k\"];\n");
}

#[test]
fn an_argument_list_behind_a_computed_member_keeps_its_comment_in_front() {
    for (text, expected) in [
        (
            "a[0] /** @type {é} */(a && b || c);\n",
            "a[0] /** @type {é} */((a && b) || c);\n",
        ),
        (
            "foo?./** @type {T} */(b);\n",
            "foo?. /** @type {T} */(b);\n",
        ),
        (
            "import /** @type {T} */(a && b || c);\n",
            "import /** @type {T} */((a && b) || c);\n",
        ),
    ] {
        assert_formats_to("a.js", text, expected);
    }
}

const COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_TYPE: &str = "type A /* b */ =
 // c
 D;
type E /* f */ = // g
 H;
type I // j

= { k: l };
type M = // n

 O;
";

const CONDITIONAL_TYPES_THAT_START_WITH_A_UNION: &str =
    "type A = (B | C extends D ? E : F)[];
type A = keyof (B | C extends D ? E : F);
type A = (B | C extends D ? E : F) extends G ? H : I;
type A = (Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb | Cccccccccccccccccccccccccccccccccccc extends D ? E : F)[];
";

const ARGUMENTS_OF_WIDE_CHARACTERS: &str =
    "const aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa = bbbbbbbbb(\"日本語日本語日本語日日日日日\");
const aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa = bbbbbbbbb(日本語日本語日本語日日日日日);
";

const NUMBER_KEYS_BESIDE_QUOTED_ONES: &str =
    "x = { 1000000000000000000000: 1, 0x10: 3, 1_0: 2, .5: 3, 1.0: 4, 999: 5, \"a-b\": 2 };
x = { 0.0000001: 1, 0.000001: 2, 1.50: 1, 123456789012345680000: 1, \"a-b\": 2 };
const { 0.0000001: a, 1: b, \"a-b\": c } = d;
";

const INFERRED_TYPES: &str = "type A = F extends ((x: any) => x is infer T) ? T : never;
type A = F extends ((x: any) => infer T) ? T : never;
type A = F extends ((x: any) => x is B) ? T : never;
type A = F extends ((x: any) => asserts x is infer T) ? T : never;
type A = F extends ((x: any) => x is infer T extends B) ? T : never;
type A = F extends (new (x: any) => infer T extends B) ? T : never;
type A = P extends (infer T) | ((o: any) => infer T) ? T : never;
type A = P extends (infer T extends B) | C ? T : never;
type A = P extends (infer T) & C ? T : never;
type A = P extends (infer T)[] ? T : never;
type A = P extends [(infer T) | B] ? T : never;
";

const COMMENTS_BEHIND_A_CALLED_FUNCTION: &str = "(function f(t) { return t }) /** a
 * b */(s, t);
(function f(t) { return t } /* a */) /* b */(s, t);
(function f(t) { return t }) /* b */ /* c */(s, t);
(function f(t) { return t }) /* b */ // c
(s, t);
(function f(t) { return t }) /* b */?.(s);
(function f(t) { return t })?. /* b */(s);
(function f(t) { return t }) /* b */();
((t) => { return t }) /* b */(s);
(function f(t) { return t }) /* b */`s`;
a = b((e) => function f(t) { return t }/* b */(s, t));
";

const PATTERNS_IN_SIGNATURES: &str = "declare const m: ({ a: { b } }: C) => D;
declare const m: ({ a: { b } }: C, d) => D;
declare const m: new ({ a: [b] }: C, d) => D;
declare const m: ({ a = { b } }: C, d) => D;
interface A { m({ a: { b } }: C, d): e; ({ a: { b } }: C, d): e; new ({ a: { b } }: C, d): e }
declare function m({ a: { b } }: C, d): e;
function m({ a: { b } }: C, d);
function m({ a: { b } }: C, d) {}
class A { constructor({ a: [b] }: C, d); constructor({ a: [b] }: C, d) { e } }
";

const MAPPED_TYPES: &str = "type A<T> = {
  [K in keyof T]: B<{ t: N }> };
type A<T> = B & {
  readonly [K in keyof T]?: B<{ t: N }> };
type A<T> = { [K in keyof T]: B<{ t: N }>
};
";

const COMPUTED_MEMBERS_IN_A_CHAIN: &str = "x = this.a[b][c]() // d
  .catch((err) => err);
x = e.a[c][d]().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
x = this.a[B].d().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
x = this.a[b].d().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
x = this.a[\"b\"][d]().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
x = this.a.#B.d().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
";

const COMMENTS_BEHIND_AN_ARROW: &str = "get = (a) => /* one */ { b; c };
d = { e: (f) => /* two */ { g; h } };
";

const BLOCK_COMMENTS_BEHIND_A_METHOD_NAME: &str = "class A { b /* one
two */ (c, d = e) { f }
constructor /** three
four */ (g) { h } }
";

const BLOCK_COMMENTS_IN_FRONT_OF_A_BODY: &str = "function f(a, b)
  /* one */ { c; }
x = { d: function (e)
/* two */ { g; } };
class A { h()
  /* three */ { i; } }
class B
/* four */ { }
";

const COMMENTS_BEHIND_UNION_MEMBERS: &str = "type A =
| // one
{ ref: string }
// two
| /* three */ B
/* four */
| C
// five
| D;
";

const LINE_COMMENTS_BEHIND_A_TYPE_NAME: &str = "type A = // one
B;
type C = // two
| D | E;
type F = // three
g extends h ? i : j;
type N = // prettier-ignore
{ o  :p };
q = // prettier-ignore
{ r  :s };
";

const COMMENTS_IN_FRONT_OF_THE_DOT: &str = "const s = a().b(c)
/**
 * one
 */ .e(100);
a().b(c) /* two */ .e(100);
";

const CASTS_BEHIND_NEW: &str = "let sheet = new (cache.sheet.constructor as { new (options: SheetOptions): StyleSheet })({ key, nonce: a.b });
const textTrackCue = new (self.TextTrackCue satisfies any)(cue.startTime, cue.endTime, cue.text);
new (a as b)();
";

const AWAIT_BEHIND_NEW: &str = "x = new (await aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.b)(c.d, e);
new (await a)();
";

const FUNCTIONS_IN_A_CONSTRUCTOR_CALL: &str = "function f() { return new Observableeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee(function (subscriber) { a; }); }
new F(function (subscriberrrrrrrrrrrrrrrrrrr) { var a = function () { b } });
new F(function (a, b, c) {});
f(function (subscriberrrrrrrrrrrrrrrrrrr) { a; });
";

const COMMENTS_IN_FRONT_OF_THE_SEMICOLON_OF_A_TYPE: &str = "type A = B /* one */;
type C = D
/* two */;

export type E = F
/* three */;

abstract class G {
h(): i
/* four */;

j }
";

const COMMENTS_BEHIND_A_COMMA_OPERATOR: &str = "(this.a = [], // one
this.b = null);
x = (a = {}, // two
a[b.c] = 10, // three
a);
(c = b(), /* four */ d);
for (a = 1, // five
b = 2; ; ) {}
";

const COMMENTS_IN_FRONT_OF_A_CONSTRUCTOR_CALL: &str = "var a = // one
b === c ? new D() : null;
var e = // two
typeof f === \"function\" ? new G() : null;
";

const NUMBERS_IN_QUOTES: &str = "a = { \"1\": 0, \"b\": 1 };
b = { \"1\": 0, \"c-d\": 1 };
c = { \"SHA-1\": 1, \"SHA-384\": { \"1\": 2, \"2.5\": 3 } };
d = { \"01\": 1, \"1.0\": 2, \"1e3\": 3 };
e = { \"0.0000001\": 1, \"100000000000000000000000\": 2 };
f = { \"0.000001\": 1, \"100000000000000000000\": 2, \"0\": 3 };
const { \"1\": g, \"h\": i } = j;
class K { \"1\" = 2; \"b\" = 3 }
";

const HERITAGE_COMMENTS: &str = "class A extends // é
B { c }
class D<T> extends
/* e */ F implements G { h }
class I implements // j
K { l }
interface M extends /* n */
O { p }
a = class extends // q
R {}
";

const TYPE_ARGUMENTS: &str = "const a = useState<
  // é
  B
>(null);
const c = useState< /* d */
  { e: f } | null
>(null);
let g: H<I< // j
string>> = new K</* l */ M>(), n: O<{ // p
 q: r }>;
";

const CLASSES_IN_ASSIGNMENTS: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaa.b = class Éaaaaaaaaaaaaaaaaaaaaaaaaaaa extends bbbbbbbbbbbbbbbb.c { a() {} };
aaaaaaaaaaaaaaaaaaaaaaaaaaa.b = class Aaaaaaaaaaaaaaaaaaaaaaaaaaaa extends bbbbbbbbbbbbbbbb.c {};
let aaaaaaaaaaaaaaaaaaaaa = (Aaaaaaaaaaaaaaa = class Aaaaaaaaaaaaaa extends Bbbbbbbbbbbbbbbbb { a() {} });
a = class A extends b.c { d() {} };
";

const COMMENTS_BEHIND_THE_KEYWORD_OF_A_FOR_HEAD: &str = "for (const p of // a
b) { c }
for (const p in // a
b) { c }
for (const p of
// é a
b) { c }
for (const p of
/* a */ /* b */
b) { c }
async () => { for await (const p of // a
b) { c } }
for (const p /* a */ of /* b */ c) {}
";

const COMMENTS_BEHIND_FINALLY: &str = "try { a } finally // c
{ b }
try { a } finally // c
{}
try { a } finally
// c
{ b }
try { a } finally
/* c */ { b }
try { a } finally /* c */ { b }
";

const TYPE_CASTS_BEHIND_A_SPREAD: &str = "f(...await /** @type {any} */ (x).y);
a = [...typeof /** @type {any} */ (x), ...new /** @type {any} */ (y)(), ...b.await /* c */ (z)];
";

const SUPPRESSED_SIGNATURES: &str = "export // prettier-ignore
function h(a: b): c /* c */;
export default // prettier-ignore
function h(a: b): c /* c */;
export // prettier-ignore
import a = b.c /* c */;
";

const LINE_COMMENTS_BEHIND_TYPE_PARAMETERS: &str = "interface A {
<B>( // c
d: e): void; new <B>( // c
d): void; <B>(this: a, // c
d): void }
type A = <B>( // c
d) => void;
type C = new <B>( // c
d) => void;
";

const COMMENTS_IN_THE_PARENTHESES_OF_A_UNION: &str = "type I = { a: (
    // c
    | A
    // d
    | B
  )[]; }
type I = { a: (
    // c
    A | B
  )[]; }
type I = { a: (
    /* c */
    A | B
  )[]; }
type I = { a: ( /* c */ A | B )[]; }
type I = { a: /* c */ ( A | B )[]; }
type I = { a: // c
( A | B )[]; }
let a: (
  // c
  A | B)[];
let a: ( // c
  A | B)[];
type A = ( // c
B | C)[];
type A = (
// c
B | C)[];
type A =
// c
(B | C)[];
type A = (
// c
B | C)[\"d\"];
type A = keyof (
// c
B | C);
type A = B<(
// c
B | C)[]>;
type A = [(
// c
B | C)[], d];
type A = (
  \"a\" | \"b\"
  // c
)[];
type A = (
  \"a\" | \"b\"
  /* c */
)[];
type A = (
  \"a\" | \"b\" // c
)[];
type A = (
  \"a\" // d
  | \"b\"
  // c
)[];
type A = (
  \"a\" | \"b\" /* d */
  // c
)[];
type A = (
  | \"a\" | \"b\"
  // c
  // d
)[];
type A = keyof (
  | \"a\" | \"b\"
  // c
);
type A = (
  // c
  | \"a\" | \"b\"
  // d
)[];
type A = B | (C | D // c
) | E;
type A = B | (C | D
// c
) | E;
type A = B & (C | D
// c
) & E;
type A = B & (C | D // c
) & E;
type A = B & (
// c
C | D
) & E;
type A = B | (
// c
C | D
) | E;
";

const COMMENTS_IN_A_SINGLE_SPECIFIER: &str = "export { a /* c */ as b } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
export { a /* c */ as b };
export { a as /* c */ b } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
export { a /* c */ } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
export { /* c */ a } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
export { a /* c */ as b, c } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
import { a /* c */ as b } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
import { a as /* c */ b } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
import { a /* c */ } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
import { /* c */ a } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
export { a // c
 as b } from \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\";
";

const LINE_COMMENTS_IN_A_CLASS_PROPERTY: &str = "class A { a = // c
3; }
class A { a = // c
b.c(\"d\"); }
class A { a: d = // c
3; }
class A { a // c
= 3; }
class A { a // c
?: B | undefined; }
";

const COMMENTS_IN_AN_IMPORT_ASSIGNMENT: &str = "import a = require /* c */ (\"b\");
import a = require( /* c */ \"b\");
import a = require( /* c */ \"b\") // d
;
";

const TYPE_COMMENTS_BETWEEN_SPECIFIERS: &str = "import { a, b, /** @type {T} */

c } from \"d\";
export { a, b, /** @type {T} */

c } from \"d\";
import { a, b, /* c */

c } from \"d\";
";

const COMMENTS_IN_A_REQUIRED_MODULE: &str = "import a = require(
/* c */
\"b\");
import a = require( /* c
*/ \"b\");
import a = require(/* cccccccccccccccccccccccccccc */ \"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\");
import a = require(\"b\"
/* c */
);
import a = require(\"b\" /* c */);
import a = require(\"b\" // c
);
import a = require(\"b\"
// c
);
import a = require(// c
\"b\");
import a = require(\"b\" /* c
*/);
";

const COMMENTS_OF_SEVERAL_LINES_IN_FRONT_OF_A_NULLABLE_TYPE: &str = "let a: (
// c1
/* c2
*/ B | null)[];
let a: keyof (
// c1
/* c2
*/ B | null);
let a: (
/* c2
*/ B | null)[];
let a: (
// c1
B | null)[];
";

const LINE_COMMENTS_IN_FRONT_OF_A_DEFAULT_VALUE: &str = "function f( // c1
a = b /* c2 */.c) { d; }
function f( // c1
/* c2 */ a = b.c) { d; }
function f( // c1
a, /* c2 */ b = c.d) { d; }
";

const BLOCK_COMMENTS_IN_FRONT_OF_AN_EQUALS_SIGN: &str = "type A
// c1
/* c2 */ = B[];
";

const COMMENTS_AROUND_THE_KEYWORD_OF_A_LOOP: &str = "for (const a
/* c1 */
of
/* c2 */
b) {}
for (const a
/* c1 */
in
/* c2 */
b) {}
for (const a /* c1 */ of /* c2 */ b) {}
for (const a // c1
of // c2
b) {}
for (a
/* c1 */
of
/* c2 */
b) {}
for (const a
// c1
of
// c2
b) {}
for (a /* b */ of // c
d) {}
for (const a /* b */ // e
of // c
d) {}
for (var a
// b
in
// c
d) {}
for (var a
// b
in d) {}
for (var a // b
in d) {}
for await (var a // b
of // c
d) {}
for (var a /* b */
of d) {}
for (var a
/* b */
of d) {}
for (const {a, // c
b} of d) {}
for (const a of /** @type {T} */ (b)) {}
for (const a // prettier-ignore
of b) {}
";

const COMMENTS_BEHIND_THE_PARENTHESES_OF_JSX: &str = "x = <P>{(<A /> /* a */) /* b */}</P>;
x = <P>{(<A /> /* a */) // b
}</P>;
x = <P>{(<A /> // a
) /* b */}</P>;
x = <P>{(<A />
// a
)
// b
}</P>;
x = <P>{((<A /> /* a */) /* b */) /* c */}</P>;
x = <P b={(<A /> /* a */) /* b */} />;
f((<A /> /* a */) /* b */);
f((<A /> // a
) /* b */);
x = [(<A /> /* a */) /* b */, c];
x = (<A /> /* a */) /* b */ || c;
";

const COMMENTS_BEHIND_A_TYPE_CAST_IN_JSX: &str =
    "x = <A>{/** @type {T} */ (a /* a */) /* b */}</A>;
x = <A>{/** @type {T} */ (a) /* b */}</A>;
x = <A>{/** @type {T} */ (a // a
) // b
}</A>;
x = <A b={/** @type {T} */ (a /* a */) /* b */} />;
";

const TYPE_CASTS_OF_DEFAULT_VALUES: &str = "function f(a =
 /** @type {T} */ (b)) {}
function f(a = // c
 /** @type {T} */ (b)) {}
const f = (a =
 /** @type {T} */ (b)) => {};
const { a =
 /** @type {T} */ (b) } = c;
const { a: d =
 /** @type {T} */ (b) } = c;
const [a =
 /** @type {T} */ (b)] = c;
function f({ a =
 /** @type {T} */ (b) }) {}
function f(a, b =
 /** @type {T} */ (b.c)) {}
";

const COMMENTS_IN_FRONT_OF_WITH_AND_WHILE: &str = "import {a} from \"b\" /* c */
 with {type:\"json\"};
export {a} from \"b\" /* c */
 with {type:\"json\"};
do { a } /* c */
while (b);
do { a }
/* c */
while (b);
do { a } /* c */
while (b);
do { a } /* c */ /* d */
while (b);
do { a } /* c
*/
while (b);
do a; /* c */
while (b);
import {a} from \"b\" /* c */ /* d
*/
 with {type:\"json\"};
";

const EMPTY_LINES_IN_THE_HEAD_OF_A_LOOP: &str = "for (const a // q

// r
of b) {}
for (const a

// r
of b) {}
";

const LINE_COMMENTS_BEHIND_BLOCK_COMMENTS_OF_A_PARAMETER: &str = "function f( // c
 /* d */ /* e */ /* g */ a = b.c) {}
";

const COMMENTS_BEHIND_PARENTHESISED_JSX_IN_AN_ATTRIBUTE: &str = "f((<a /> // 1
), /* 2 */
 b);
f((<a /> // 1
) /* 2 */
, b);
x = [(<a /> // 1
) /* 2
 x */ , // 3
 b];
x = <P b={(<a /> // 1
) /* 2 */} c />;
";

const TYPES_IN_THE_HEAD_OF_A_LOOP: &str = "for (const a /** @type {T} */ of b) {}
for (const a /** @type {T} */ in b) {}
for (const a of // 2
 /** @type {T} */ (b)) {}
for (const a /* x */ /** @type {T} */ of b) {}
";

const COMMENTS_BELOW_THE_BRACKET_OF_AN_ARRAY_TYPE: &str = "type A = B[
/* c
 x */ /* d
 x */];
type A = B[
/* 1 */ /* 2
 x */];
type A = B[ // d
 /* c
 x */ /* e
 x */];
";

const COMMENTS_IN_FRONT_OF_A_NULLABLE_OBJECT: &str = "type A = ( /* c1
 x */ { b /* d */: C } | null)[];
type A = ( /* c1
 x */ { b: C } | /* d */ null)[];
";

const TWO_TYPES_IN_THE_HEAD_OF_A_LOOP: &str = "for (const a /** @type {T} */  of // c2
 /** @type {T} */ (b)) {}
for (const a of // c2
 /** @type {T} */ (b)) {}
";

const COMMENTS_IN_THE_TYPE_ARGUMENTS_OF_NEW: &str = "const createdFunctions = new Map<string,
// c0
(...args: unknown[]) => unknown>();
";

const LINE_COMMENTS_IN_FRONT_OF_A_LOOP_KEYWORD: &str = "for (const { a, b } // c
of c) d;
for ([a, b] // c
of c) d;
for (a.b(c).d // c
of c) d;
for (a // c
of c) d;
for (a /* c */
of c) d;
for (a
/* c */
of c) d;
for (a
// c
in c) d;
for (const a // c
// d

/* e */ in c) d;
for ((a // c
) /* d */ of b) c;
for ((a /* c */
) /* d */ of b) c;
for (a /* c
 x */ of b) c;
";

const COMMENTS_BEHIND_THE_COLON_OF_A_RETURN_TYPE: &str = "class A { show(): /* c0 */\x20
void { a } }
class A { show(): /* c0 */ void { a } }
class A { show()/* c0 */: void { a } }
class A { show()/* c0 */
: void { a } }
class A { show(a): /* c0 */\x20
void { a } }
function show(): /* c0 */\x20
void { a }
class A { show(): // c0
void { a } }
function f(): /* c0 */ T /* c1 */
{ a }
x = { f(): /* c0 */ T { a } }
";

const IGNORED_SEQUENCES: &str = "x = /* prettier-ignore */ ((/* c2 */ b), c);
x = /* prettier-ignore */ ((b), c   +1);
f(/* prettier-ignore */ ((/* c2 */ b), c   +1));
x = /* c1 */ /* prettier-ignore */ ((/* c2 */ b), c   +1);
";

const NESTLED_COMMENTS_IN_FRONT_OF_PARAMETERS: &str = "function f(/** a
 *//**
 * @type {T}
 */
 b) {}
class A { f(/** a
 *//**
 * @type {T}
 */
 b, c) {} }
";

const TYPE_COMMENTS_BEHIND_AN_EQUALS_SIGN: &str = "a ||=
/** @type {T} */ // c2
 b;
a =
/** @type {T} */ // c2
 b;
a =
/* a */ // c2
 b;
let a =
/** @type {T} */ // c2
 b;
const a = /** @type {T} */ // c2
 b.c();
";

const TYPE_COMMENTS_BEHIND_TYPED_VARIABLES: &str = "let a: B = /** @type {T} */ // c1
 [];
let a: B = /** @type {T} */ // c1
 { c };
let a: B = // c1
 [];
";

const IGNORE_COMMENTS_IN_FRONT_OF_BODIES: &str = "function f() // prettier-ignore
{ a  .b; c  .d }
function f() // prettier-ignore
{ \"use strict\"; a  .b; c  .d }
function f() // c
{ \"use strict\"; a  .b }
function f() // c
{ \"use strict\" }
class A { a<B>(c: D): // prettier-ignore
 E { f  .g } }
class A { m() // prettier-ignore
{ a  .b; c  .d } }
x = function () // prettier-ignore
{ a  .b; c  .d };
function f()
// prettier-ignore
{ a  .b; c  .d }
function f() // prettier-ignore
{ ; a  .b; c  .d }
";

const LINE_COMMENTS_IN_FRONT_OF_DIRECTIVES: &str = "function f() // prettier-ignore
{ \"use strict\"; a  .b; c  .d }
function f() // c
{ \"use strict\"; a  .b }
function f() // c
{ \"use strict\" }
function f() // prettier-ignore
{ \"use strict\" }
function f() // c
{ \"use strict\"; \"use client\" }
class A { m() // c
{ \"use strict\"; a  .b } }
x = () => // c
{ \"use strict\"; a  .b }
function f() { // c
 \"use strict\"; a  .b }
function f() // prettier-ignore
{ 'use strict'; 'b'; a  .b }
function f() // prettier-ignore
{ 'use strict'; }
function f() { // prettier-ignore
 'use strict'; }
";

const IGNORED_CLASS_FIELDS: &str = "class A {
// prettier-ignore
z  ?
}
class A {
// prettier-ignore
z  ? ;
b  }
class A {
// prettier-ignore
[z]  ?
}
class A {
// prettier-ignore
[z  ]
}
class A {
// prettier-ignore
static  [z  ] ;
}
class A {
// prettier-ignore
z  ?: B  <C>
}
class A {
// prettier-ignore
z  ? = c
}
class A {
// prettier-ignore
[z  ] /* c */ ;
}
class A {
// prettier-ignore
[z /* c */ ]
}
class A {
[z  ] /* prettier-ignore */
}
class A {
[z  ] /* c */;
}
class A {
accessor  [z  ]; // prettier-ignore
}
class A {
// prettier-ignore
[\"z\"  ]
}
";

const COMMENTS_IN_FRONT_OF_NON_NULL_MARKS: &str = "function f() { return a.bbbbbbbbbbbbb(c).ddddddddddddddd /* e */![f].ggggggggggggggg(h).iiiiiiiiiiiiiiiiiiiiiiiii(); }
x = a.b(c)!.d(e).f /* g */![h].i(j).k(function () { l });
const wrapper = document.querySelector(\".wrapper\").parentElement /* may be null */!.getBoundingClientRect().toJSON();
const wrapper = document.querySelector(\".wrapper\").parentElement /* prettier-ignore */!.getBoundingClientRect().toJSON();
const wrapper = document.querySelector(\".wrapper\").parentElement! /* may be null */.getBoundingClientRect().toJSON();
const wrapper = document.querySelector(\".wrapper\").parentElement! /* a */!.getBoundingClientRect().toJSON();
const wrapper = document.querySelector(\".wrapper\").parentElement() /* a */!.getBoundingClientRect().toJSON();
const wrapper = document.querySelector(\".wrapper\").parentElement /* a */ /* b */!.getBoundingClientRect().toJSON();
const wrapper = document.querySelector(\".wrapper\")[parentElement] /* a */!.getBoundingClientRect().toJSON();
const wrapper = document /* a */!.querySelector(\".wrapper\").parentElement.getBoundingClientRect().toJSON();
const wrapper = (document /* a */)!.querySelector(\".wrapper\").parentElement.getBoundingClientRect().toJSON();
const wrapper = (document.querySelector(\".wrapper\").parentElement /* a */)!.getBoundingClientRect().toJSON();
const wrapper = (document.querySelector(\".wrapper\").parentElement // a
)!.getBoundingClientRect().toJSON();
a /* a */!.b;
a.b /* a */!.c;
a.b() /* a */!();
";

#[test]
fn a_comment_stays_on_its_side_of_the_equals_sign_of_a_type() {
    assert_matches_prettier("a.ts", COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_TYPE);
}

#[test]
fn a_union_at_the_start_of_parentheses_has_no_space_in_front() {
    assert_matches_prettier("a.ts", CONDITIONAL_TYPES_THAT_START_WITH_A_UNION);
}

#[test]
fn the_length_of_an_argument_is_its_number_of_characters() {
    assert_matches_prettier("a.js", ARGUMENTS_OF_WIDE_CHARACTERS);
}

#[test]
fn the_superclass_of_a_class_in_an_assignment_breaks_in_parentheses() {
    assert_matches_prettier("classes.js", CLASSES_IN_ASSIGNMENTS);
}

#[test]
fn a_type_cast_on_the_left_of_an_assignment_stays_there() {
    let source = "if (a !== (/** @type {any} */ (b)[c] ??= d(b))) {\n}\n";
    assert_formats_to("assignments.js", source, source);
}

#[test]
fn a_comment_behind_a_heritage_keyword_goes_behind_the_name() {
    assert_matches_prettier("heritage.ts", HERITAGE_COMMENTS);
}

#[test]
fn a_comment_in_front_of_the_only_type_argument_breaks_the_list() {
    assert_matches_prettier("arguments.ts", TYPE_ARGUMENTS);
}

#[test]
fn a_comment_behind_a_comma_operator_does_not_break_the_assignment() {
    assert_matches_prettier("sequence.js", COMMENTS_BEHIND_A_COMMA_OPERATOR);
}

#[test]
fn a_comment_behind_an_equals_sign_stays_in_front_of_a_constructor_call() {
    assert_matches_prettier("constructor.js", COMMENTS_IN_FRONT_OF_A_CONSTRUCTOR_CALL);
}

#[test]
fn a_number_in_quotes_is_a_number_only_when_the_key_stays_the_same() {
    for quotes in ["as-needed", "consistent", "preserve"] {
        let options = format!(r#"{{"endOfLine":"auto","quoteProps":"{quotes}"}}"#);
        assert_same(&options, "numbers.js", NUMBERS_IN_QUOTES);
        assert_same(&options, "numbers.ts", NUMBERS_IN_QUOTES);
    }
}

#[test]
fn a_comment_in_front_of_the_semicolon_of_a_type_alias_stays_with_it() {
    assert_matches_prettier(
        "semicolons.ts",
        COMMENTS_IN_FRONT_OF_THE_SEMICOLON_OF_A_TYPE,
    );
}

#[test]
fn a_cast_behind_new_breaks_in_its_parentheses() {
    assert_matches_prettier("new.ts", CASTS_BEHIND_NEW);
}

#[test]
fn an_await_behind_new_does_not_break_in_its_parentheses() {
    assert_matches_prettier("new.js", AWAIT_BEHIND_NEW);
}

#[test]
fn the_parameters_of_a_function_in_a_constructor_call_may_break() {
    assert_matches_prettier("methods.js", FUNCTIONS_IN_A_CONSTRUCTOR_CALL);
}

#[test]
fn a_comment_on_a_new_line_in_front_of_a_dot_stays_there() {
    assert_matches_prettier("dots.js", COMMENTS_IN_FRONT_OF_THE_DOT);
}

#[test]
fn comments_behind_a_commented_union_member_are_indented_with_it() {
    assert_matches_prettier("members.ts", COMMENTS_BEHIND_UNION_MEMBERS);
}

#[test]
fn a_line_comment_behind_the_equals_sign_of_a_type_gets_its_own_line() {
    assert_matches_prettier("types.ts", LINE_COMMENTS_BEHIND_A_TYPE_NAME);
}

#[test]
fn a_comment_behind_an_arrow_does_not_indent_the_body() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_AN_ARROW);
}

#[test]
fn a_comment_of_several_lines_behind_a_method_name_keeps_the_parameters_together() {
    assert_matches_prettier("a.js", BLOCK_COMMENTS_BEHIND_A_METHOD_NAME);
}

#[test]
fn a_comment_on_a_new_line_in_front_of_a_body_joins_the_head() {
    assert_matches_prettier("a.js", BLOCK_COMMENTS_IN_FRONT_OF_A_BODY);
}

#[test]
fn an_inferred_type_takes_parentheses_only_with_a_constraint() {
    assert_matches_prettier("a.ts", INFERRED_TYPES);
}

#[test]
fn a_comment_behind_a_called_function_goes_to_its_argument() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_A_CALLED_FUNCTION);
}

#[test]
fn a_nested_pattern_breaks_in_a_signature_without_a_body() {
    assert_matches_prettier("a.ts", PATTERNS_IN_SIGNATURES);
}

#[test]
fn a_mapped_type_collapses_like_an_object() {
    assert_matches_prettier("a.ts", MAPPED_TYPES);
    assert_same(
        r#"{"endOfLine":"auto","objectWrap":"collapse"}"#,
        "a.ts",
        MAPPED_TYPES,
    );
}

#[test]
fn a_computed_member_in_front_of_a_chain_stays_on_its_line() {
    assert_matches_prettier("a.js", COMPUTED_MEMBERS_IN_A_CHAIN);
}

#[test]
fn a_number_key_is_quoted_only_when_its_name_stays_the_same() {
    assert_matches_prettier("a.js", NUMBER_KEYS_BESIDE_QUOTED_ONES);
    assert_same(
        r#"{"endOfLine":"auto","quoteProps":"consistent"}"#,
        "a.js",
        NUMBER_KEYS_BESIDE_QUOTED_ONES,
    );
}

#[test]
fn nested_ternaries_take_time_in_proportion_to_their_depth() {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    for (open, close) in [
        ("a ? (", ") : d"),
        ("a ? b : f(", ")"),
        ("a ? null : <b>{", "}</b>"),
    ] {
        let source = format!("x = {}c{};\n", open.repeat(60), close.repeat(60));
        let options = r#"{"experimentalTernaries":true}"#;
        let printed = format_stdin(rasp, &["fmt"], options, "a.jsx", &source);
        assert_eq!(printed.matches('?').count(), 60);
    }
}

#[test]
fn a_comment_behind_the_keyword_of_a_for_head_stays_there() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_THE_KEYWORD_OF_A_FOR_HEAD);
}

#[test]
fn a_comment_behind_finally_goes_into_the_block() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_FINALLY);
}

#[test]
fn a_type_cast_behind_a_spread_and_a_keyword_keeps_its_parentheses() {
    assert_matches_prettier("a.js", TYPE_CASTS_BEHIND_A_SPREAD);
}

#[test]
fn a_suppressed_exported_signature_prints_its_comment_once() {
    assert_matches_prettier("a.ts", SUPPRESSED_SIGNATURES);
}

#[test]
fn a_line_comment_behind_the_type_parameters_of_a_signature_stays() {
    assert_matches_prettier("a.ts", LINE_COMMENTS_BEHIND_TYPE_PARAMETERS);
}

#[test]
fn comments_in_the_parentheses_of_a_union_stay_in_them() {
    assert_matches_prettier("a.ts", COMMENTS_IN_THE_PARENTHESES_OF_A_UNION);
}

#[test]
fn a_comment_in_the_only_specifier_does_not_break_the_line() {
    assert_matches_prettier("a.ts", COMMENTS_IN_A_SINGLE_SPECIFIER);
}

#[test]
fn a_line_comment_in_a_class_property_goes_behind_the_value() {
    assert_matches_prettier("a.ts", LINE_COMMENTS_IN_A_CLASS_PROPERTY);
}

#[test]
fn a_block_comment_in_an_import_assignment_does_not_break_the_line() {
    assert_matches_prettier("a.ts", COMMENTS_IN_AN_IMPORT_ASSIGNMENT);
}

#[test]
fn a_line_comment_in_the_head_of_a_loop_goes_into_the_body() {
    assert_formats_to(
        "a.js",
        "for (const a of b // c\n) {\n  d;\n}\n",
        "for (const a of b) {\n  // c\n  d;\n}\n",
    );
}

#[test]
fn a_block_comment_behind_a_line_comment_and_a_return_type_stays_behind_it() {
    assert_formats_to(
        "a.ts",
        "function f(): A // b\n/* c */ {}\n",
        "function f(): A {\n  // b\n  /* c */\n}\n",
    );
}

#[test]
fn a_type_comment_between_specifiers_leads_the_next_one() {
    assert_matches_prettier("a.js", TYPE_COMMENTS_BETWEEN_SPECIFIERS);
}

#[test]
fn a_line_comment_and_a_comment_above_a_member_stay_apart_in_a_default_value() {
    for source in [
        "function f(a = b // c1\n// c2\n.c) {}\n",
        "enum A { a = b // c1\n// c2\n.c }\n",
    ] {
        let output = format_stdin(
            Path::new(env!("CARGO_BIN_EXE_rasp")),
            &["fmt"],
            "{}",
            "a.ts",
            source,
        );
        assert!(
            output.contains("a = b // c1\n    // c2\n    .c,"),
            "{output}"
        );
    }
}

#[test]
fn a_comment_in_an_import_assignment_breaks_the_parentheses() {
    assert_matches_prettier("a.ts", COMMENTS_IN_A_REQUIRED_MODULE);
}

#[test]
fn a_comment_of_several_lines_goes_in_front_of_a_nullable_type() {
    assert_matches_prettier(
        "a.ts",
        COMMENTS_OF_SEVERAL_LINES_IN_FRONT_OF_A_NULLABLE_TYPE,
    );
}

#[test]
fn a_line_comment_breaks_the_parameters_with_a_block_comment_behind_it() {
    assert_matches_prettier("a.js", LINE_COMMENTS_IN_FRONT_OF_A_DEFAULT_VALUE);
}

#[test]
fn a_type_stays_on_the_line_of_a_block_comment_in_front_of_the_equals_sign() {
    assert_matches_prettier("a.ts", BLOCK_COMMENTS_IN_FRONT_OF_AN_EQUALS_SIGN);
}

#[test]
fn comments_around_the_keyword_of_a_loop_stay_in_order() {
    assert_matches_prettier("a.js", COMMENTS_AROUND_THE_KEYWORD_OF_A_LOOP);
}

#[test]
fn comments_behind_the_parentheses_of_jsx_stay_in_the_braces() {
    assert_matches_prettier("a.jsx", COMMENTS_BEHIND_THE_PARENTHESES_OF_JSX);
}

#[test]
fn comments_behind_a_type_cast_in_jsx_stay_in_the_braces() {
    assert_matches_prettier("a.jsx", COMMENTS_BEHIND_A_TYPE_CAST_IN_JSX);
}

#[test]
fn a_type_cast_of_a_default_value_stays_with_it() {
    assert_matches_prettier("a.js", TYPE_CASTS_OF_DEFAULT_VALUES);
}

#[test]
fn a_comment_in_front_of_with_or_while_stays_on_its_line() {
    assert_matches_prettier("a.js", COMMENTS_IN_FRONT_OF_WITH_AND_WHILE);
}

#[test]
fn an_empty_line_between_the_comments_in_the_head_of_a_loop_stays() {
    assert_matches_prettier("a.js", EMPTY_LINES_IN_THE_HEAD_OF_A_LOOP);
}

#[test]
fn a_line_comment_breaks_the_parameters_with_block_comments_behind_it() {
    assert_matches_prettier("a.js", LINE_COMMENTS_BEHIND_BLOCK_COMMENTS_OF_A_PARAMETER);
}

#[test]
fn comments_behind_parenthesised_jsx_in_an_attribute_stay_in_order() {
    assert_matches_prettier("a.jsx", COMMENTS_BEHIND_PARENTHESISED_JSX_IN_AN_ATTRIBUTE);
}

#[test]
fn a_type_in_the_head_of_a_loop_stays_behind_the_keyword() {
    assert_matches_prettier("a.js", TYPES_IN_THE_HEAD_OF_A_LOOP);
}

#[test]
fn comments_below_the_bracket_of_an_array_type_go_below_it() {
    assert_matches_prettier("a.ts", COMMENTS_BELOW_THE_BRACKET_OF_AN_ARRAY_TYPE);
}

#[test]
fn a_comment_in_front_of_a_nullable_object_goes_in_front_of_its_parentheses() {
    assert_matches_prettier("a.ts", COMMENTS_IN_FRONT_OF_A_NULLABLE_OBJECT);
}

#[test]
fn two_types_in_the_head_of_a_loop_stay() {
    assert_matches_prettier("a.js", TWO_TYPES_IN_THE_HEAD_OF_A_LOOP);
}

#[test]
fn a_comment_in_the_type_arguments_of_new_does_not_move_it() {
    assert_matches_prettier("a.ts", COMMENTS_IN_THE_TYPE_ARGUMENTS_OF_NEW);
}

#[test]
fn a_line_comment_in_front_of_a_loop_keyword_breaks_the_left_side() {
    assert_matches_prettier("a.js", LINE_COMMENTS_IN_FRONT_OF_A_LOOP_KEYWORD);
}

#[test]
fn a_comment_behind_the_colon_of_a_return_type_stays_there() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_THE_COLON_OF_A_RETURN_TYPE);
}

#[test]
fn the_comments_in_an_ignored_sequence_print_once() {
    assert_matches_prettier("a.js", IGNORED_SEQUENCES);
}

#[test]
fn a_comment_in_front_of_an_array_type_does_not_hide_the_one_behind_it() {
    assert_formats_to(
        "a.ts",
        "type A = (// c1
B /*
 */)[];
type C = {
  items: ({
    // the id
    id: string;
  } /*
   * all of them
   */)[];
};
",
        "type A =
  // c1
  B[/*
   */];
type C = {
  items: {
    // the id
    id: string;
  }[/*
   * all of them
   */];
};
",
    );
}

#[test]
fn nestled_comments_in_front_of_parameters_stay_together() {
    assert_matches_prettier("a.js", NESTLED_COMMENTS_IN_FRONT_OF_PARAMETERS);
}

#[test]
fn a_type_comment_behind_an_equals_sign_is_no_type_cast() {
    assert_matches_prettier("a.ts", TYPE_COMMENTS_BEHIND_AN_EQUALS_SIGN);
}

#[test]
fn comments_in_front_of_an_operator_and_a_type_cast_stay() {
    let options = r#"{"endOfLine": "auto", "experimentalOperatorPosition": "start"}"#;
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let expected = "x =
  a // 1
  // 2
  || /** @type {T} */ (b);
";
    for source in [
        "x = a // 1
// 2
|| /** @type {T} */ (b);
",
        expected,
    ] {
        assert_eq!(
            format_stdin(rasp, &["fmt"], options, "a.js", source),
            expected
        );
    }
}

#[test]
fn nestled_comments_in_front_of_a_type_cast_stay_behind_the_operator() {
    let options = r#"{"endOfLine": "auto", "experimentalOperatorPosition": "start"}"#;
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let expected = "x =
  a // 1
  // 2
  || /** a
   *//**
   * @type {T}
   */ (b);
";
    for source in [
        "x = a // 1
|| // 2
/** a
 *//**
 * @type {T}
 */ (b);
",
        expected,
    ] {
        assert_eq!(
            format_stdin(rasp, &["fmt"], options, "a.js", source),
            expected
        );
    }
}

#[test]
fn a_type_comment_behind_a_typed_variable_breaks_behind_the_equals_sign() {
    assert_matches_prettier("a.ts", TYPE_COMMENTS_BEHIND_TYPED_VARIABLES);
}

#[test]
fn an_ignore_comment_in_front_of_a_body_ignores_its_first_statement() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_IN_FRONT_OF_BODIES);
}

#[test]
fn a_line_comment_in_front_of_a_body_stays_in_front_of_typescript_directives() {
    assert_matches_prettier("a.ts", LINE_COMMENTS_IN_FRONT_OF_DIRECTIVES);
}

#[test]
fn an_ignore_comment_in_front_of_an_experimental_ternary_is_obeyed() {
    let options = r#"{"endOfLine":"auto","experimentalTernaries":true}"#;
    let text = "x = /* prettier-ignore */ a?b:   c;\nlet y = /* prettier-ignore */ a?b:\n  c;\nx = { a: /* prettier-ignore */ a?b:   c };\nx = /* c */ a?b:   c;\n";
    assert_same(options, "a.js", text);
}

#[test]
fn a_comment_behind_a_union_type_stays_on_its_line() {
    assert_formats_to(
        "a.ts",
        "type A // c\n= B | C; // d\nlet x;\n",
        "type A =\n  // c\n  B | C; // d\nlet x;\n",
    );
}

#[test]
fn an_ignored_class_field_keeps_its_brackets_and_its_question_mark() {
    assert_matches_prettier("a.ts", IGNORED_CLASS_FIELDS);
}

#[test]
fn a_comment_in_front_of_a_non_null_mark_does_not_break_the_line() {
    assert_matches_prettier("a.ts", COMMENTS_IN_FRONT_OF_NON_NULL_MARKS);
}

fn assert_keeps(name: &str, source: &str) {
    let options = r#"{"endOfLine":"auto"}"#;
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    assert_eq!(
        format_stdin(rasp, &["fmt"], options, name, source),
        source,
        "{name}"
    );
}

#[test]
fn a_line_comment_in_front_of_other_comments_of_a_tag_stays_in_the_tag() {
    assert_formats_to(
        "a.jsx",
        "a = <B c= // d
/* e */ \"f\">g</B>;
",
        "a = (
  <B
    c=/* e */ \"f\" // d
  >
    g
  </B>
);
",
    );
}

#[test]
fn a_comment_in_a_suppressed_arrow_body_prints_once() {
    assert_keeps(
        "a.ts",
        "const a = /* prettier-ignore */ async b => c => ({ d } /* e */);
f(
  (b) =>
    // prettier-ignore
    ({ c }) /* d */,
);
export function h(
  // c
  a: b,
): // prettier-ignore
c;
",
    );
    assert_formats_to(
        "a.js",
        "const a = b => // prettier-ignore
 ({ c } /* d */
);
",
        "const a = (b) =>
  // prettier-ignore
  ({ c }); /* d */
",
    );
}

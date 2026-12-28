#![cfg(feature = "js")]

#[path = "support/prettier_options.rs"]
mod prettier_options;

use std::path::Path;

use prettier_options::{assert_formats_to, assert_matches_prettier, format_stdin, prettier};

const NESTED_PATTERNS_IN_SIGNATURES: &str = "declare function f({ a, it: { b } }: T, c: number): void;
declare function f(c: number, { a, it: { b } }: T): void;
class A { constructor({ a, it: { b } }: T, c); constructor(private x = { a: { b } }) {} set x({ a, it: { b } }) {} }
declare function f(this: Z, { a, it: { b } }: T): void;
declare function f(/* c */ { a, it: { b } }: T): void;
declare function f({ a, it: { b } }: T, ...d): void;
type A = { m: ({ a, it: { b } }: T, c) => void };
";

const LINE_COMMENTS_BEHIND_THE_PARENTHESIS_OF_SIGNATURES: &str = "interface A { <B, D = E<B>>( // é
 a?: B, b: D): D }
interface A { <B>( // c
 a?: B): D }
interface A { m<B>( // c
 a?: B): D }
interface A { m( // c
 a?: B): D }
interface A { new <B>( // c
 a?: B): D }
type A = <B>( // c
 a?: B) => D;
type A = new <B>( // c
 a?: B) => D;
x = <B,>( // c
 a?: B): D => {};
interface A { <B>( // c
 ...a: B): D }
interface A { <B>( // c
 // d
 a: B): D }
interface A { <B>( // c

 // d
 a: B): D }
";

const LINE_COMMENTS_IN_PARENTHESES_OF_OPERANDS: &str = "type A = | (// é
 B | C) | D;
interface F { a: (// c
 | {
 a: 1} | {b: 1}) & D }
let a: (// c
 | {
 a: 1} | {b: 1}) & D;
type A = // b
 (// c
 | {
 a: 1} | {b: 1}) & {
 k?: D};
function f(a: (// c
 | {
 a: 1} | {b: 1}) & D) {}
type A = F<(// c
 | {
 a: 1} | {b: 1}) & D>;
";

const OPERATORS_IN_CASTS: &str = r#"x = foo ? c.d.update(sourceMapString).digest("hex", /** @type {T} */ (compilation.outputOptions.hashFunction), 1,2) : null;
{const h = /** @type {string} */ (u && createHash(/** @type {Algorithm} */ (compilation.outputOptions.hashFunction)).update(sourceMapString).digest("heaccountIsActive"));}
{const h = /** @type {string} */ (u && createHash(compilation.outputOptions.hashFunction).update(sourceMapString).digest("heaccountIsActivexxxxxxxxxxx"));}
{const h = /** @type {string} */ (u && createHash(compilation.outputOptions.hashFunctionOfTheDevelopmentBuild));}
{const h = /** @type {string} */ (u && v && createHash(compilation.outputOptions.hashFunctionOfTheDevelopmentBuild));}
{const h = /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive);}
h = /** @type {string} */ (u && createHash(compilation.outputOptions.hashFunctionOfTheDevelopmentBuild).a.b.c());
h = /** @type {string} */ (u && a.b(compilation.outputOptions.hashFunctionOfTheDevelopmentBuild).c(compilation.outputOptions.hashFunctionOfTheDevelopmentBuild).d());
h = /** @type {string} */ (u || (() => { return 1 })());
h = /** @type {string} */ (u + createHash(compilation.outputOptions.hashFunctionOfTheDevelopmentBuild));
h = /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive);
h += /** @type {string} */ (requestCarriesTheTokenOfTheSession + sessionIsNotOlderThanTheLimit + accountIsActive);
var h = /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive);
x = {h : /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive)};
class A {h = /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive)}
function f() {return /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive)}
function f() {throw /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive)}
x = () => /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive);
f(() => /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive));
if (/** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive)) {}
while (/** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive)) {}
x = !/** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive);
x = /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive).foo;
x = /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive).foo();
x = /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive)();
x = d ? /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive) : 1;
x = <div a={/** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive)}/>;
for (;/** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive);) {}
function f() {return /** @type {string} */ (hasTokens && isNotExpired)}
function f() {return /** @type {string} */ (a, b)}
x = /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit && accountIsActive) ? 1 : 2;
x = /** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit) && accountIsActive;
switch (/** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit)) {}
do {} while (/** @type {string} */ (requestCarriesTheTokenOfTheSession && sessionIsNotOlderThanTheLimit));
x = /** @type {string} */ (requestCarriesTheTokenOfTheSession % sessionIsNotOlderThanTheLimit * 3 == 4);
"#;

const COMMENTS_BEHIND_KEYWORDS: &str = "do {} // é
 while (a);
do {} while // c
 (a);
try {} catch // c
 {}
try {} catch (e) // c
 {}
try {} catch (e) // c
 {d}
try {} catch {} finally // c
 {}
try {} catch {} finally // c
 {d}
for /* c */ (;/** @type {A} */
 (b);) {}
for /* c */ ( /* d */ ; /* e */ b;) {}
for // é
 (;/** @type {A} */
 (b);) {}
try {} catch (e)
// é
 {}
try {} catch (e)
// c
 {d}
try {} catch (e) /* c */
 {d}
try {} catch (e) /* c */ // d
 {d}
try {} catch (e) // c
 // d
 {d}
try {} catch ({e}) // c
 {d}
try {} catch (e /* a */) // c
 {d}
try {} catch
// c
 {d}
try {} catch /* c */
 {d}
try {} catch /* a */ // c
 {d}
try {} catch // a
 // c
 {d}
try {} catch // a
 {/* b */}
try {} catch // a
 {} finally {}
try {} finally
// c
 {}
try {} finally /* c */
 {}
try {} finally /* a */ // c
 {d}
try {} finally // a
 // c
 {d}
try {} finally // a
 {/* b */}
try {} // a
 finally // b
 {}
try {} /* a */ finally // b
 {c}
try {} /* a */ catch // b
 {c}
try {} // a
 catch // b
 {c}
do {} /* a */ // c
 while (a);
do {a} // c
 while (a)
do {a} // c
 while (a); b;
do {} while /* a */ // c
 (a);
do {} while // c
 (a); b;
do {} while // c
 (/* d */ a);
";

const COMMENTS_AROUND_TYPES_AND_HERITAGE: &str = r#"class A extends // é
 B {}
class A extends // c
 B {a}
class A extends
// c
 B {a}
class A extends
/* c */
 B {a}
class A implements // c
 C {a}
class A implements // c
 C, D {a}
interface A extends // c
 B {a}
let v // c
: A = b;
let v /* c */ : A = b;
let v
// c
: A = b;
function f(a // c
: A) {}
function f(a // c
: A, b) {}
function f(a? // c
: A, b) {}
function f(a /* c */ ?: A, b) {}
function f(a, b // c
: A) {}
function f(a
// c
: A, b) {}
type F = (a // c
: A) => B;
type F = (a // c
: A, b: 1) => B;
type F = (a, ...b /* c */ : A) => B;
interface A { m(a // c
: A): B }
interface A { [k /* c */ : string]: any }
interface A { [k: string] /* c */ : any }
class A { x /* c */ : number = 1 }
class A { x: number // c
 = 1 }
class A { x // c
 = 1 }
class A { declare y /* c */ : 2 }
export const a /* c */ : 1 = b;
declare const a /* c */ : 1;
declare const a // c
 : 1;
type F = (a: A) // c
 => B;
class A extends // c
 B<T> {}
class A extends // c
 B implements C {a}
class A extends // c
 (a, b) {a}
class A extends // c
 a.b.c {a}
class A extends // c
 f(b) {a}
class A<T> extends // c
 B {a}
class A<T> extends // c
 // d
 B {a}
class A extends // c

 // d
 B {a}
class A /* b */ extends // c
 B {a}
class A // b
 extends // c
 B {a}
x = class A extends // c
 B {a}
class A extends /* c */
 B {a}
class A extends /* c */ // d
 B {a}
interface A extends /* c */
 B {a}
interface A<T> extends // c
 B {a}
interface A<T> extends // c
 B, C {a}
interface A extends // c
 B, C {a}
interface A extends // c
 B {}
interface A extends // c
 B<T> {}
interface A extends // c
 B.C {}
class A extends // c
 B<T> implements C, D {}
class A implements // c
 C.D {}
type F = new (a) // c
 => B;
type F = <T>(a) // c
 => B;
type F = ({a}) // c
 => B;
class A { [x] // c
 = 1 }
class A { x = // c
 1 }
class A { x?: B // c
 = 1 }
class A { accessor x // c
 = 1 }
class A { x // prettier-ignore
 = 1 }
class A { x = // é
 "s" }
class A { x // c
 = "s" }
class A { x = // c
 a + b }
class A { x // c
 = a + b }
class A { x = // c
 class {} }
class A { x = // c
 true }
class A { x = // c
 1; y = 2 }
class A { x // c
 = 1; y = 2 }
class A { #x = // c
 1; y = 2 }
class A { static x = // c
 1; y = 2 }
class A { x = // c
 (a, b) }
"#;

#[test]
fn comments_around_types_heritage_and_class_values() {
    assert_matches_prettier("members.ts", COMMENTS_AROUND_TYPES_AND_HERITAGE);
}

#[test]
fn nested_patterns_break_in_signatures() {
    assert_matches_prettier("signatures.ts", NESTED_PATTERNS_IN_SIGNATURES);
}

#[test]
fn a_line_comment_stays_behind_the_parenthesis_of_a_signature() {
    assert_matches_prettier(
        "comments.ts",
        LINE_COMMENTS_BEHIND_THE_PARENTHESIS_OF_SIGNATURES,
    );
}

#[test]
fn a_line_comment_leaves_the_parentheses_of_an_operand() {
    assert_matches_prettier("operands.ts", LINE_COMMENTS_IN_PARENTHESES_OF_OPERANDS);
}

#[test]
fn operators_in_a_cast_print_as_the_content_of_its_parentheses() {
    assert_matches_prettier("casts.jsx", OPERATORS_IN_CASTS);
}

#[test]
fn comments_behind_catch_finally_do_and_for_keep_to_their_clause() {
    assert_matches_prettier("clauses.js", COMMENTS_BEHIND_KEYWORDS);
}

fn last_run_of_prettier(options: &str, name: &str, first: &str) -> String {
    let mut output = first.to_owned();
    for _ in 0..6 {
        let next = format_stdin(&prettier(), &[], options, name, &output);
        if next == output {
            return output;
        }
        output = next;
    }
    panic!("{name} with {options}: Prettier does not settle");
}

fn assert_matches_the_last_run_of_prettier(name: &str, text: &str) {
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let mut is_moved = false;
    for options in [
        r#"{"endOfLine":"auto"}"#,
        r#"{"endOfLine":"auto","printWidth":40,"semi":false}"#,
    ] {
        for source in [
            text.to_owned(),
            text.replace('\n', "\r\n"),
            format!("\u{feff}{}", text.trim_end()),
        ] {
            let first = format_stdin(&prettier(), &[], options, name, &source);
            let last = last_run_of_prettier(options, name, &first);
            is_moved |= first != last;
            for input in [&source, &last] {
                let actual = format_stdin(rasp, &["fmt"], options, name, input);
                assert_eq!(actual, last, "{name} with {options}");
            }
        }
    }
    assert!(is_moved, "{name}: Prettier's first run is its last");
}

const COMMENTS_IN_HERITAGE_CLAUSES: &str = "class A extends // c
// d
B {a}
class A implements
// c
B, C {a}
class A implements // c
// d
B, C {a}
class A implements
/* c */ B, C {a}
class A implements /* c
 */ B, C {a}
interface A extends
// c
B, C {a}
interface A extends // c
// d
B, C {a}
interface A extends
/** c */ B, C {a}
interface A extends /* c
 */ B, C {a}
class A<T> extends // c
(/* d */ B) {a}
interface A extends // c
/* d */ B {a}
";

const COMMENTS_IN_HERITAGE_CLAUSES_THAT_PRETTIER_MOVES_AGAIN: &str = "class A implements
// c
B {a}
interface A extends
// c
B {a}
";

#[test]
fn a_comment_leaves_a_heritage_clause_only_from_the_line_of_its_keyword() {
    assert_matches_prettier("heritage.ts", COMMENTS_IN_HERITAGE_CLAUSES);
    assert_matches_the_last_run_of_prettier(
        "heritage.ts",
        COMMENTS_IN_HERITAGE_CLAUSES_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const LINE_COMMENTS_ON_BOTH_SIDES_OF_AN_EQUALS_SIGN_THAT_PRETTIER_MOVES_AGAIN: &str =
    "class A { x // c
 = // é
 1; y = 2 }
class A { x: 1 // c
 = // d
 foo(1, 2); y = 2 }
let x // c
 = // d
 1; y = 2
class A { accessor x // c
 = // d
 foo(1, 2) }
";

#[test]
fn two_line_comments_around_an_equals_sign_stay_with_their_value() {
    assert_matches_the_last_run_of_prettier(
        "values.ts",
        LINE_COMMENTS_ON_BOTH_SIDES_OF_AN_EQUALS_SIGN_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const COMMENTS_AROUND_A_CATCH_PARAMETER: &str = "try {} catch (e /* a */ // one
) /* b */ // two
{}
try {} catch (e) /* c
 */ {}
try {} catch (e) /* c
 */ {a}
try {} catch (e // d
) // e
  {a}
";

#[test]
fn comments_around_a_catch_parameter_keep_their_order() {
    assert_matches_prettier("catch.ts", COMMENTS_AROUND_A_CATCH_PARAMETER);
}

const COMMENTS_AROUND_A_DEFINITE_MARKER: &str = "class A { f! /* é */ : string }
class A { f /* c */ ! : string }
class A { f /* c */ ! /* d */ : string; g }
";

#[test]
fn a_definite_marker_stays_on_the_line_of_its_member() {
    assert_matches_prettier("definite.ts", COMMENTS_AROUND_A_DEFINITE_MARKER);
}

const COMMENTS_OF_THE_FIRST_MEMBER: &str = "type A = // from x
  /* k */ B | C;
type A = // from x
  /* k */ | B | C;
type A = // from x
  /** k */
 B | C;
";

#[test]
fn a_comment_of_the_first_member_follows_a_line_comment() {
    assert_matches_prettier("members.ts", COMMENTS_OF_THE_FIRST_MEMBER);
}

const CASTS_BEHIND_LINE_COMMENTS: &str = "(a = // z
/** @type {X} */ (b)) => c;
function f(a = // z
/** @type {X} */ (b)) {}
function f({ a = // z
/** @type {X} */ (b) }) {}
";

#[test]
fn a_type_cast_stays_in_front_of_its_parenthesis_in_a_default_value() {
    assert_matches_prettier("casts.js", CASTS_BEHIND_LINE_COMMENTS);
}

const COMMENTS_IN_LOOP_HEADS: &str = "for (const a // c
of b) c;
for (const a /* é */ of b) c;
for (const a /* c
 d */ of b) c;
for (const a
// c
of b) c;
for (const a of // c
b) c;
for (const a of /* c */ b) c;
for (const a of
/* c */ b) c;
for (const a of /* c */
b) c;
for (const a of
// c
b) c;
for (const a of // c
// d
b) c;
for (const a // d
of // c
b) c;
for (const a of b
// c
) c;
for (const a of b
// c
) {c}
for (const a of b /* c */) {c}
for (const a of b /* c
 d */) {c}
for (const a of b
/* c */) {c}
for (const a of b /* c */
) {c}
for (const a of b
// c
) {}
for (const a of b
// c
) ;
for (const a of b) // c
 {c}
for (const a of b) // c
 c
for (const a of b)
// c
 c
for (a // c
in b) {c}
for (a.b // c
in b) {c}
for (a // c
of b) {c}
for (const {a, b} // c
of b) {c}
for (const a in // c
b) c;
for (const a in b
// c
) c;
for await (const a of // c
b) c;
for await (const a // c
of b) c;
for (const a of // c
[a, b, () => { c }]) c;
for (const a of // c
foo(aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, aaaaaaaaaa)) c;
for // c
(const a of b) c;
for ( // c
const a of b) c;
for ( /* c */ const a of b) c;
for (
// c
const a of b) c;
for /* c */ (a in b) c;
";

const COMMENTS_IN_LOOP_HEADS_THAT_PRETTIER_MOVES_AGAIN: &str = "for (const a of b // c
) c;
for (const a of b // c
) {c}
for (const a of b // c
) {}
for (const a in b // c
) c;
for (const a in b // c
) {c}
";

#[test]
fn comments_of_a_loop_head_stay_on_their_side_of_the_keyword() {
    assert_matches_prettier("loops.js", COMMENTS_IN_LOOP_HEADS);
    assert_matches_the_last_run_of_prettier(
        "loops.js",
        COMMENTS_IN_LOOP_HEADS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const OWN_LINE_COMMENTS_IN_A_FOR_HEAD: &str = "for (let i = 0
// c
; i < 1; i++) { a }
for (let i = 0 // d
// c
; i < 1; i++) { a }
for (let i = 0; i < 1
// c
; i++) { a }
for (let i = 0; i < 1; i++
// c
) { a }
for (let i = 0; i < 1; i++ // c
) { a }
for (let i = 0; i < 1; i++ /* c */
) { a }
for (let i = 0; i < 1; i++ // d
 // c
) { a }
for (let i = 0; i < 1; (i++)
// c
) { a }
for (let i = 0; i < 1; i++
// c
) a;
for (; a
// c
; i++) a;
for (let i = 0; // d
 i < 1; i++) { a }
";

#[test]
fn an_own_line_comment_of_a_for_head_leads_what_follows() {
    assert_matches_prettier("for.js", OWN_LINE_COMMENTS_IN_A_FOR_HEAD);
}

const COMMENTS_INSIDE_SPECIFIERS: &str = r#"export { d2 /* a
 b */ as e2 };
export { d2 as /* a
 b */ e2 };
export { /* a
 b */ d2 as e2 };
export { d2 as e2 /* a
 b */ };
export { d2
/* c */
as e2 };
export { d2
/* c */ as e2 };
export { d2 /* c */
as e2 };
export { d2 as
/* c */
e2 };
export { d2 as
/* c */
e2, b };
export { d2 as // c
e2, b };
export { b, d2 as // c
e2 };
export { d2 as // c
e2 };
export { d2 // c
 as /* a */ e2 };
export { d2 as /* a
 b */ e2, b };
import { b as
/* c */
c2 } from "x";
import { b
/* c */
as c2 } from "x";
import { b /* c */
as c2 } from "x";
import { b /* a
 c */ as c2 } from "x";
import { b as /* a
 c */ c2 } from "x";
import { b as /* a
 c */ c2, d } from "x";
import { a, b as
/* c */
c2 } from "x";
import { type b as
/* c */
c2 } from "x";
import { type /* c */ b as c2 } from "x";
import { type
/* c */
b as c2 } from "x";
import { type // c
b as c2 } from "x";
import { type // c
b } from "x";
import { type /* a
 c */ b } from "x";
export { type
/* c */
b as c2 };
export { type // c
b };
import someLongName = require("some-long-module-name/with/a/path");
import someLongName = require(/* c */ "some-long-module-name/with/a/path");
"#;

const COMMENTS_INSIDE_SPECIFIERS_THAT_PRETTIER_MOVES_AGAIN: &str = r#"import { a, b as
/** @type {b} */
c2 } from "x";
"#;

#[test]
fn a_comment_of_its_own_line_leads_the_whole_specifier() {
    assert_matches_prettier("specifiers.ts", COMMENTS_INSIDE_SPECIFIERS);
    assert_matches_the_last_run_of_prettier(
        "specifiers.ts",
        COMMENTS_INSIDE_SPECIFIERS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const COMMENTS_IN_REQUIRE_CALLS: &str = r#"import r = require /* c */ ("a");
import r = require( /* c */ "a");
import r = require("a" /* c */ );
import r = require("a" // c
 );
import r = require( // c
"a");
import r = require(
// c
"a");
import r = require("a"
// c
);
import r = require("a"
/* c */
);
import r = require("a" /* c
 d */ );
import r = require("a") /* c */;
"#;

#[test]
fn a_comment_stays_on_the_line_of_a_required_module() {
    assert_matches_prettier("require.ts", COMMENTS_IN_REQUIRE_CALLS);
}

const COMMENTS_BEHIND_ELSE: &str = "if (a) { b; } else
// c
if (c) d; else { e }
if (a) { b; } else // c
if (c) d; else { e }
if (a) { b; } else /* c */ if (c) d; else { e }
if (a) { b; } else /* c */
if (c) d; else { e }
if (a) { b; } else
/* c */ if (c) d; else { e }
if (a) { b; } else /* a
 b */ if (c) d; else { e }
if (a) { b; } else
/* c */
if (c) {d} else { e }
if (a) { b; } else
// c
if (c) {d}
if (a) { b; } else
// c
// d
if (c) {d}
if (a) { b; } else // c
// d
if (c) {d}
if (a) { b; } else /* c */ // d
if (c) {d}
if (a) { b; } else /**
 * c
 */ if (c) {d}
";

#[test]
fn an_own_line_comment_behind_else_indents_the_if() {
    assert_matches_prettier("else.js", COMMENTS_BEHIND_ELSE);
}

const COMMENTS_BEHIND_CASTS: &str = "x = <a>{/** @type {U} */ (c || d
// k
) /* k1 */}</a>
x = <a>{/** @type {U} */ (c || d) /* k1 */}</a>
x = <a>{/** @type {U} */ (c) /* k1 */}</a>
x = <a>{/** @type {U} */ (c) // k1
}</a>
x = <a>{/** @type {U} */ (c)
// k1
}</a>
x = <a b={/** @type {U} */ (c) /* k1 */}/>
x = <a b={/** @type {U} */ (c // d
) /* k1 */}/>
x = <a>{/** @type {U} */ (c // d
) /* k1 */}</a>
x = <a>{/** @type {U} */ (c /* d */) /* k1 */}</a>
x = <a>{/** @type {U} */ (c /* d */ ) /* k1 */ /* k2 */}</a>
x = <a>{/** @type {U} */ (c // d
) // e
}</a>
x = `${/** @type {U} */ (c // d
) /* k1 */}`
";

const COMMENTS_BEHIND_CASTS_THAT_PRETTIER_MOVES_AGAIN: &str = "x = <a {.../** @type {U} */ (c // d
) /* k1 */}/>
";

#[test]
fn a_comment_behind_a_cast_with_a_comment_stays_in_its_braces() {
    assert_matches_prettier("casts.jsx", COMMENTS_BEHIND_CASTS);
    assert_matches_the_last_run_of_prettier(
        "casts.jsx",
        COMMENTS_BEHIND_CASTS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const COMMENTS_IN_FRONT_OF_A_BODY: &str = "function h()
/* c */
{ b }
function h()
/* c */ { b }
function h()
// c
{ b }
function h()
// c
// d
{ b }
function h()
/* c */
/* d */
{ b }
function h()
/* c */
// d
{ b }
function h()
/* c
 d */
{ b }
function h()
/**
 * c
 */
{ b }
function h()
/* c */
{}
function h(a)
/* c */
{ b }
function h
/* c */
() { b }
function h /* c */
() { b }
function h
/* c */
(a) { b }
function h
/* c */
() {}
x = function
/* c */
() { b }
x = function (a)
/* c */
{ b }
x = (a) =>
/* c */
{ b }
class A { m()
/* c */
{ b } }
class A { m
/* c */
() { b } }
class A { m
// c
(a) { b } }
class A { m /* c */ () { b } }
x = { m // c
() {} }
x = { m() // c
 {} }
";

const COMMENTS_IN_FRONT_OF_A_BODY_THAT_PRETTIER_MOVES_AGAIN: &str = "function h
// c
() { b }
function h // c
() { b }
x = function // c
 () { b }
class A { m
// c
() { b } }
x = { m
// c
() {} }
x = { async *m
// c
() {}, c }
";

#[test]
fn a_comment_in_front_of_a_function_body_stays_behind_the_parameters() {
    assert_matches_prettier("bodies.js", COMMENTS_IN_FRONT_OF_A_BODY);
    assert_matches_the_last_run_of_prettier(
        "bodies.js",
        COMMENTS_IN_FRONT_OF_A_BODY_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const COMMENTS_BEHIND_MEMBER_NAMES: &str = r#"interface A { a /* c */ : T }
interface A { a /* c */: T; b }
interface A { a /* c
 d */ : T; b }
interface A { "a" /* c */ : T }
interface A { [a /* c */] : T }
interface A { a /* c */ /* d */ : T }
interface A { a // c
 : T }
interface A { a /* c */; b }
interface A { readonly a /* c */ : { b } }
interface A { a /* prettier-ignore */ : { b  } }
type A = { a /* c */ : T }
class A { a /* c */ : T }
class A { a? /* c */ : T }
"#;

#[test]
fn a_comment_behind_a_member_name_takes_no_space_in_front_of_the_colon() {
    assert_matches_prettier("names.ts", COMMENTS_BEHIND_MEMBER_NAMES);
}

const MEMBERS_AND_FUNCTIONS_WITH_SEVERAL_COMMENTS: &str = "class A { a // c
 ?; b }
class A { a! // c
: T; b; }
for (const a of b // c
// d
) {c}
";

const MEMBERS_AND_FUNCTIONS_WITH_SEVERAL_COMMENTS_THAT_PRETTIER_MOVES_AGAIN: &str = "function f
// a
() // b
 {}
";

#[test]
fn several_comments_of_a_member_or_a_function_keep_their_order() {
    assert_matches_prettier("several.ts", MEMBERS_AND_FUNCTIONS_WITH_SEVERAL_COMMENTS);
    assert_matches_the_last_run_of_prettier(
        "several.ts",
        MEMBERS_AND_FUNCTIONS_WITH_SEVERAL_COMMENTS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const CASTS_AND_IGNORED_NAMES_IN_LOOP_HEADS: &str = "for (const a // prettier-ignore
of b) c;
for (const   {a} // prettier-ignore
of b) c;
for (const a /* prettier-ignore */ of b) c;
for (/** @type {T} */ (a // c
) of b) c;
for (/** @type {T} */ (a /* c */) of b) c;
for (/** @type {T} */ (a) /* c */ of b) c;
for (a.b /** @type {X} */ of c) d;
for (a.b /* d */ /** @type {X} */ of c) d;
for (a.b /** @type {X} */ of (c)) d;
for (const a // d
 /** @type {X} */ of (c)) d;
";

#[test]
fn a_cast_or_an_ignored_name_in_a_loop_head_keeps_its_comment() {
    assert_matches_prettier("heads.js", CASTS_AND_IGNORED_NAMES_IN_LOOP_HEADS);
}

const COMMENTS_IN_IMPORT_TYPES: &str = r#"type A = import(
  "a" // c
).B;
type A = import(
  // c
  "a"
).B;
type A = import(
  // a
  "a" // c
);
type A = import(/* a */ "a" /* c */).B;
type A = import("a", { with: { "resolution-mode": "import" } } // c
).B;
type A = import("a" // prettier-ignore
).B;
type A = import("a").B // c
type A = import("a") /* c */;
type A = typeof import("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
type A = import("a", { with: { "resolution-mode": "import" } } // prettier-ignore
).B;
type A = import("a", /* prettier-ignore */ { with: { "resolution-mode":   "import" } }).B;
type A = import(
  // prettier-ignore
  'a'
).B;
type A = import("a") /* c */ .B;
type A = import("a"). /* c */ B;
type A = import("a") // c
.B;
type A = import(
  /* c */
  "a"
).B;
type A = X | import(
  // c
  "a"
).B;
"#;

#[test]
fn comments_of_an_import_type_stay_inside_its_parentheses() {
    assert_matches_prettier("import_types.ts", COMMENTS_IN_IMPORT_TYPES);
}

const COMMENTS_OF_CLASS_HEADS_AND_BODIES: &str = "class A<
  /** c */
  T,
> implements B<T> {
  a;
}
class A<
  // c
  T,
> implements B<T> {
  a;
}
class A<
  /** c */
  T,
> extends C implements B<T> {
  a;
}
class /* c */ Aaaaaaaaaaaaaaaaaaaaaaaaaaaaa implements Baaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa {}
function f(): void /* c */
{ a }
class A { f(): void /* c */
{ a } }
function f(): void
// c
{ a }
interface A<
  /** c */
  T,
> extends B<T> {
  a;
}
";

const COMMENTS_OF_CLASS_HEADS_AND_BODIES_THAT_PRETTIER_MOVES_AGAIN: &str = "class A { a
/* c */
? // d
: T; b }
class A { f
// c
(): void { a } }
function f
// c
() /* d */{ a }
class A { f(): void
/* c */
{ a } }
function f(): void
/* c */
{ a }
";

#[test]
fn a_comment_of_a_type_parameter_keeps_implements_on_its_line() {
    assert_matches_prettier("heads.ts", COMMENTS_OF_CLASS_HEADS_AND_BODIES);
    assert_matches_the_last_run_of_prettier(
        "heads.ts",
        COMMENTS_OF_CLASS_HEADS_AND_BODIES_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const COMMENTS_IN_FRONT_OF_OBJECT_METHOD_PARAMETERS: &str = "x = { m: function
/* c */
() { b }, c }
class A { m
/* c */
() { b } c }
class A { m
/* c */
() {} c }
class A { get m
/* c */
() { b } c }
class A { static async m
/* c */
() { b } c }
class A { m /* c */ () { b } c }
function f
/* c */
() {}
function f
/* c */
() { b }
x = function f
/* c */
() { b }
";

const COMMENTS_IN_FRONT_OF_OBJECT_METHOD_PARAMETERS_THAT_PRETTIER_MOVES_AGAIN: &str = "x = { m
/* c */
() { b } }
x = { m
// c
() { b } }
x = { get m
/* c */
() { b } }
x = { get m
// c
() { b } }
x = { async *m
// c
() { b }, c }
x = { m: function
// c
() { b }, c }
class A { m
// c
() { b } c }
class A { m
// c
() {} c }
class A { constructor
// c
() { b } c }
class A { [m]
// c
() { b } c }
class A { m // c
 () { b } c }
x = { m // c
 () { b } }
function f
// c
() { b }
function f
// c
() {}
x = function
// c
() { b }
";

#[test]
fn an_own_line_comment_of_a_method_goes_into_its_body() {
    assert_matches_prettier("methods.ts", COMMENTS_IN_FRONT_OF_OBJECT_METHOD_PARAMETERS);
    assert_matches_the_last_run_of_prettier(
        "methods.ts",
        COMMENTS_IN_FRONT_OF_OBJECT_METHOD_PARAMETERS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const MULTI_LINE_COMMENTS_IN_FRONT_OF_PARAMETERS: &str = "function f /* a
b */ (/* c */ this: A) {}
function f /* a
b */ (/* c */ a: A) {}
function f /* a
b */ (/* c */ a) {}
function f /* a
b */ (
/* c */ a) {}
function f /* a
b */ (
/* c */ this) {}
function f /* a
b */ (/* c */ {a}) {}
function f /* a
b */ (a, b) {}
function f /* a
b */ (a /* c */, b) {}
function f /* a
b */ (/* c */ a, b) {}
function f (/* c */ a, b) {}
function f (
/* c */ a, b) {}
function f /* a
b */ (this: A) {}
x = { m /* a
b */ (/* c */ a, b) {} }
class A { m /* a
b */ (/* c */ a, b) {} }
class A { m /* a
b */ (/* c */ this: A) {} }
";

#[test]
fn a_multi_line_comment_leaves_the_parameters_on_one_line() {
    assert_matches_prettier("parameters.ts", MULTI_LINE_COMMENTS_IN_FRONT_OF_PARAMETERS);
}

const COMMENTS_OF_PARAMETERS_AND_BODIES: &str = r#"x = { m()
/* c */
{ b } }
x = { m(a)
/* c */
{ b }, d }
x = { get m()
/* c */
{ b } }
class A // c
<T> implements B<T> { a }
class A<T> // c
implements B<T> { a }
class A<T /* c */> implements B<T> { a }
type A = import("a"
/* c */
);
type A = import("a"). // c
B;
type A = import("a") // d
. /* c */ B;
type A = import("a"). /* c */ B;
abstract class A { abstract f /* a
b */ (a: B, c: D): Pr }
class A { a! /* c */ // d
: T; b }
class A { [a /* a
b */]!: T; b }
class A { [a /* c */]!: T; b }
class A { [a] /* c */!: T; b }
function f(): T // prettier-ignore
 {   b ( );  c ( ) }
function f() // prettier-ignore
 {   b ( );  c ( ) }
class A { m(): T // prettier-ignore
 {   b ( );  c ( ) } }
x = { m(): T // prettier-ignore
 {   b ( );  c ( ) } }
x = function (): T // prettier-ignore
 {   b ( );  c ( ) }
function f(): T /* prettier-ignore */ {   b ( );  c ( ) }
function f(a,b) // prettier-ignore
 {   b ( );  c ( ) }
class A { m(a,b) // prettier-ignore
 {   b ( );  c ( ) } }
x = { m(a,b) // prettier-ignore
 {   b ( );  c ( ) } }
function f(a,b) /* prettier-ignore */ {   b ( );  c ( ) }
function f() // prettier-ignore
 {   "use strict" ;  c ( ) }
class A { constructor(private a, b) // prettier-ignore
 {   b ( );  c ( ) } }
class A { constructor /* a
 b */ (private a, b) { c } }
function f() // c
 {   b ( );  c ( ) }
function f() // c
 // prettier-ignore
 {   b ( );  c ( ) }
"#;

const COMMENTS_OF_PARAMETERS_AND_BODIES_THAT_PRETTIER_MOVES_AGAIN: &str = r#"x = { m(a): T
/* c */
{ b } }
x = { m
/** c */ () { b } }
type A = import("a"
/* c */
).B;
type A = import("a").
// c
B;
type A = import("a").
/* c */
B;
"#;

#[test]
fn comments_behind_parameters_stay_there_and_an_ignore_comment_is_for_the_first_statement() {
    assert_matches_prettier("bodies.ts", COMMENTS_OF_PARAMETERS_AND_BODIES);
    assert_matches_the_last_run_of_prettier(
        "bodies.ts",
        COMMENTS_OF_PARAMETERS_AND_BODIES_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const JSDOC_IN_FRONT_OF_PARAMETERS: &str = r#"function f
/**
 * c
 */
(a) { b; }
function f
/**
 * c
 */
(a) {}
declare function f
/**
 * c
 */
(a): T;
x = function
/**
 * c
 */
(a) { b };
x = <T,>
/**
 * c
 */
(a) => b;
class A { m /**
 * c
 */ (a) { b } }
function f
// c
(a) { b; }
function f
/** c */
(a) { b; }
const o = { m() /* a */
/* b */ { x; } };
const o = { m()
/* a */
/* b */ { x; } };
class A // c
<T> implements B {}
class A { x! /* a */ // b
: string; }
class A { [y/* a
 b */]!: T }
class A { x /** @type {T} */ = (1) }
class A { x = /** @type {T} */ (1) }
class A { x /* c */ = (1) }
type A = import(/* c */ "a").// d
B;
type A = import("a").// d
B;
type A<T extends /**
 * c
 */
U> = T;
function f<T extends /**
 * c
 */
U>() {}
type A<T extends /* c */ U> = T;
type A<T extends // c
U> = T;
interface I { (a: b): c
// k
;

 d: e }
class A { m(a: b): c
// k
;

 d: e }
function f(): void // prettier-ignore
{ a  ( b ); }
"#;

const JSDOC_IN_FRONT_OF_PARAMETERS_THAT_PRETTIER_MOVES_AGAIN: &str = "x = { m
/**
 * c
 */
(a) { b } }
x = { get x
/* a
 b */ () { return 1; } }
";

#[test]
fn a_jsdoc_comment_in_front_of_the_parameters_stays_in_them() {
    assert_matches_prettier("jsdoc.ts", JSDOC_IN_FRONT_OF_PARAMETERS);
    assert_matches_the_last_run_of_prettier(
        "jsdoc.ts",
        JSDOC_IN_FRONT_OF_PARAMETERS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const COMMENTS_AROUND_CONSTRAINTS: &str = "type A<T extends /* c */
U> = T;
type A<T extends /** c */
U> = T;
type A<T extends /* c
 */ U> = T;
type A<T extends /* c
 */
U> = T;
type A<T extends // c
U> = T;
type A<T // c
extends U> = T;
type A<T /* c
 */ extends U> = T;
type A<T extends /* a */ // c
U> = T;
type A<T = /* c
 */
U> = T;
type A<T = /* c */
U> = T;
class A<T extends /** c
 */
U> {}
foo()
// k
;

bar()
foo

// k
;

bar()
foo = 1
// k
;
bar()
let a = b
// k
;

let c
";

const COMMENTS_AROUND_CONSTRAINTS_THAT_PRETTIER_MOVES_AGAIN: &str = "type A<T extends
/* c */
U> = T;
type A<T extends
// c
U> = T;
";

#[test]
fn a_comment_behind_extends_or_a_statement_keeps_its_place() {
    assert_matches_prettier("constraints.ts", COMMENTS_AROUND_CONSTRAINTS);
    assert_matches_the_last_run_of_prettier(
        "constraints.ts",
        COMMENTS_AROUND_CONSTRAINTS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const BLANK_LINES_AROUND_COMMENTS_OF_MEMBERS: &str = "interface I { a: b
// k
;

 d: e }
interface I { [a: b]: c
// k
;

 d: e }
interface I { new (a: b): c
// k
;

 d: e }
interface I { m(a: b): c
// k
;

 d: e }
type I = { a: b
// k
,

 d: e }
class A { [a: b]: c
// k
;

 d: e }
class A { m(a: b): c
// k
;

 d: e }
class A { m()
// k
;

 d: e }
class A { m()

// k
;
 d: e }
class A { m()

// k
;

 d: e }
declare function f(): a
// k
;

b()
class A { m(): c /* k */;

 d: e }
class A { m(): c // k
;

 d: e }
interface I { m(): c // k
;

 d: e }
interface I { m(): c /* k */;

 d: e }
";

#[test]
fn a_comment_in_front_of_a_semicolon_adds_no_blank_line() {
    assert_matches_prettier("blank.ts", BLANK_LINES_AROUND_COMMENTS_OF_MEMBERS);
}

const DEFINITE_MARKERS_AND_CASTS: &str = "class A { f! /* c */ : string }
class A { f! /* c */: string }
class A { f! // c
: string; g }
class A { f /* c */ ! // d
: string; g }
class A { x // c
/** @type {T} */ = (1) }
let x /** @type {T} */ = (1);
x /** @type {T} */ = (1);
class A { x /** @type {T} */ = 1 }
class A { static x /** @type {T} */ = (1) }
class A { x /** @type {T} */ : T = (1) }
class A { f /* c */ ! /* d */ // e
: string; g }
class A { [f] /* c */ ! /* d */ // e
: string; g }
class A { x!: // c
string; }
class A { x!:
// c
string; }
class A { x! /* a */ : // c
string; }
class A { x! /* a */ : /* b */ string // d
; y }
";

const DEFINITE_MARKERS_AND_CASTS_THAT_PRETTIER_MOVES_AGAIN: &str = "class A { f!
/* c */
: string }
class A { f!
// c
: string; g }
";

#[test]
fn comments_of_a_definite_member_and_casts_of_a_value_stay_with_them() {
    assert_matches_prettier("markers.ts", DEFINITE_MARKERS_AND_CASTS);
    assert_matches_the_last_run_of_prettier(
        "markers.ts",
        DEFINITE_MARKERS_AND_CASTS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const COMMENTS_IN_FRONT_OF_PARENTHESES_AND_BODIES: &str = r#"type A = import("a").
/* c */ B;
type A = import("a"). /* c */
B;
type A = import("a"). /* c */ // d
B;
x = { m /**
 * a
 */ (a) { b } }
abstract class A { abstract m
/**
 * a
 */ (a: b): T; d }
declare function f /**
 * a
 */
 (a: b): T;
declare function f
/**
 * a
 */
 (a: b): T;
function f /**
 * a
 */
 (a: b): T {}
class A { a! /* c */
: T; d }
class A { a! /* c */ /* e */
: T; d }
function f(): T /* prettier-ignore */ // c
 { a ( ) }
class A { m
  /**
   * c
   */
  (a): T; n() {} }
class A { m
  /**
   * c
   */
  (a): T; m(a) {} }
class A { constructor
  /**
   * c
   */
  (a); constructor(a) {} }
"#;

const COMMENTS_IN_FRONT_OF_PARENTHESES_AND_BODIES_THAT_PRETTIER_MOVES_AGAIN: &str = "x = { m
/**
 * a
 */ (a) { b } }
";

#[test]
fn a_comment_in_front_of_parentheses_or_a_body_stays_with_its_function() {
    assert_matches_prettier("functions.ts", COMMENTS_IN_FRONT_OF_PARENTHESES_AND_BODIES);
    assert_matches_the_last_run_of_prettier(
        "functions.ts",
        COMMENTS_IN_FRONT_OF_PARENTHESES_AND_BODIES_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const BLANK_LINES_BEHIND_PARENTHESES_WITH_COMMENTS: &str = "x = (
  a
  // c
);

foo();
x = (
  a
  // c
);
foo();
x = (
  a

  // c
);
foo();
x = (
  a

  // c
);

foo();
x = (
  a
  // c
  // d
);

foo();
const x = (
  a
  /* c */
);

foo();
export default (
  a
  // c
);

foo();
type X = (
  A
  // c
);

foo();
class A { a = (
  b
  // c
);

  d }
class A { a = (
  b
  // c
);
  d }
foo(
  a
  // c
);

foo();
(
  a()
  // c
);

foo();
x = (
  a
  // c
)

foo()
x = (
  a
  // )
);

foo();
return_ = a
  // )
;

foo();
";

const BLANK_LINES_BEHIND_PARENTHESES_WITH_COMMENTS_THAT_PRETTIER_MOVES_AGAIN: &str = "x = () => (
  a
  // c
);

foo();
";

#[test]
fn a_blank_line_follows_the_comment_that_ends_a_parenthesised_value() {
    assert_matches_prettier(
        "blank_parentheses.ts",
        BLANK_LINES_BEHIND_PARENTHESES_WITH_COMMENTS,
    );
    assert_matches_the_last_run_of_prettier(
        "blank_parentheses.ts",
        BLANK_LINES_BEHIND_PARENTHESES_WITH_COMMENTS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const COMMENTS_BEFORE_TERMINATORS_AND_CASTS: &str = "abstract class A { abstract m<T>
/**
 * c
 */
(a): T; b }
class A { 'a' /* c */ ! /* d */ : T; }
class A { 'a' /* c */ ! /* d */
: T; }
class A { 'a' /* c */ ! // d
: T; }
class A { 'a' /* c */ ! : T; }
class A { 'a'! /* c */
: T; }
class A { 'a-b' /* c */ ! /* d */
: T; }
class A { ['a'] /* c */ ! /* d */
: T; }
class A { a /* c */ ! /* d */
: T; }
class A { m<T> /* k
 x */ (a: T) { b; } }
class A { m<T> /* k
 x */ (a: T): T; }
class A { m<T>
/**
 * c
 */
(a): T { b; } }
class A { m<T>
/**
 * c
 */
(a): T {} }
foo() /* c */;

b;
foo() // c
;

b;
foo()
  .a()
  // .b()
  // .c()
;

b;
foo()
  .a()
  // .b()
;

b;
foo()
  .a()
  // .b()
;
b;
foo()
/* c */;

b;
foo()
/* c */
;

b;
foo()
// c
;[a].b;
foo()
// c

;

b;
function f() /* prettier-ignore */ {b ( )}
function f() { foo()
  .a()
  // .b()
;

}
function f() { return foo()
  .a()
  // .b()
;

}
function f(a) /* c */ /* prettier-ignore */ {b ( )}
function f(a) /* prettier-ignore */ /* c */ {b ( )}
function f(a) /* prettier-ignore */ {b ( )}
function f(a): T /* c */ /* prettier-ignore */ {b ( )}
function f(a): T /* prettier-ignore */ {b ( )}
function f<T>
/**
 * c
 */
(a) { b; }
import a from 'a'
// c
;

b;
switch (a) { case 1: { a }
// c
;

case 2: }
type A = B
// c
;

b;
x = <(T /* k */)>a;
x = <T /* k */> /* l */ a;
x = <T /* k */>a;
x = <T // k
>{ a };
x = <T // prettier-ignore
>a;
x = <T>( // k1
// k2
a);
x = <
  T // k1
  // k2
>a;
x = foo()
  .a()
  // .b()
;

b;
x = { m<T>
/**
 * c
 */
(a) { b; } };
x = { m<T>
/**
 * c
 */
(a) {} };
{ foo()
  .a()
  // .b()
;

b }
class A { [y /* c */]!: number; }
class A { [y // c
]!: number; }
class A { [y] /* c */ !: number; }
z = <T /* a */>/* b */
(<any>xxxxxxxxxxxxxxxxxxxxxxxxxx.yyyyyyyyyyyyyyyyyyyyyyyy(zzzzzzzzzzzzzzzzzzzzzzzzz, aaaaaaaaaaaaaa));
const x = <T /* a */>( // b
  y
);
const a = <T // c
> /* d */ b;
const a = <A<B // c
>> // d
b;
try {} catch (e) /* prettier-ignore */
// k
{ a }
try {} catch (e) // k
{ a }
try {} catch (e) /* c */
// k
{ a }
try {} catch (e) // prettier-ignore
{ a ( ) }
class A {
  x = 1

  // c
  ;
  y
}
class A {
  x = 1

  // c
  ;[y]
}
class A { x = 1 // a

;
y }
class A { x = 1

;
y }
class A { x = 1 // a

// b
;
y }
try {} catch (e) /* prettier-ignore */ /* c */
{ a }
try {} catch ( e  /* prettier-ignore */ ) { a }
x = ((a
// c
) /* d */ /* e */) // f
;

y;
foo(a
// c
) /* d */;

y;
";

const COMMENTS_BEFORE_TERMINATORS_AND_CASTS_THAT_PRETTIER_MOVES_AGAIN: &str =
    "function f(a): T /* prettier-ignore */ // c
 {b ( )}
class A { 'a'!
/* c */
: T; }
switch (a) { case 1: a; foo()
  // .b()
  /* c */
;

// d
case 2: b }
switch (a) { case 1: foo()
  .a()
  // .b()
;

case 2: }
switch (a) { case 1: foo()
  .a()
  // .b()
;
case 2: }
switch (a) { case 1: foo()
  // .b()
;
}
switch (a) { case 1: if (a) foo()
  // .b()
;

case 2: }
switch (a) { default: foo()
  // .b()
;

// d
 }
x = <T>(
/* k1 */
// k2
a);
x = <T>(
// k1
a);
class A { [y
// c
]!: number; [z]?; [w]; }
class A { [y
/* c */
]!: number; }
class A { ['y'
/* c */
]!: number; }
z = <T>(
/* a */

/* b */
xxxxxxxxxxxxxxxxxxxxxxxxxx.yyyyyyyyyyyyyyyyyyyyyyyy(zzzzzzzzzzzzzzzzzzzzzzzzz, aaaaaaaaaaaaaa));
const a = <
  T
  // c
>b;
const a = <
  T
  /* c */
>b;
";

#[test]
fn a_comment_in_front_of_a_semicolon_a_colon_or_a_cast_stays_where_prettier_prints_it() {
    assert_matches_prettier("terminators.ts", COMMENTS_BEFORE_TERMINATORS_AND_CASTS);
    assert_matches_the_last_run_of_prettier(
        "terminators.ts",
        COMMENTS_BEFORE_TERMINATORS_AND_CASTS_THAT_PRETTIER_MOVES_AGAIN,
    );
}

const BLANK_LINES_AROUND_COMMENTS_BEFORE_SEMICOLONS: &str = "declare function f()
// c
;

g()
declare function f()

// c
;

g()
declare function f(a): B
// c
;

g()
declare function f(a): B

// c
;

g()
declare function f(a): B

// c

;[1].g()
export declare function f()
// c
;

g()
export declare function f()

// c
;

g()
export declare function f()

// c

;[1].g()
export function f(a): B

// c

;[1].g()
export default function f(a): B

// c

;[1].g()
function f(a: C): B
// c
;

g()
function f(a: C): B

// c
;

g()
function f(a: C): B

// c

;[1].g()
import x = require('a')
// c
;

g()
import x = require('a')

// c
;

g()
import x = require('a')

// c

;[1].g()
export = a
// c
;

g()
export = a

// c
;

g()
export = a

// c

;[1].g()
export as namespace A
// c
;

g()
export as namespace A

// c
;

g()
export as namespace A

// c

;[1].g()
declare module 'a'
// c
;

g()
declare module 'a'

// c
;

g()
declare module 'a'

// c

;[1].g()
type A = B
// c
;

g()
type A = B

// c
;

g()
export type A = B
// c
;

g()
export type A = B

// c
;

g()
export type A = B

// c

;[1].g()
export const a = b
// c
;

g()
export const a = b

// c
;

g()
export const a = b

// c

;[1].g()
const a = b
// c
;

g()
const a = b

// c
;

g()
const a = b

// c

;[1].g()
let a
// c
;

g()
let a

// c
;

g()
let a

// c

;[1].g()
declare const a: B
// c
;

g()
declare const a: B

// c
;

g()
declare const a: B

// c

;[1].g()
import a from 'a'
// c
;

g()
import a from 'a'

// c
;

g()
import a from 'a'

// c

;[1].g()
import 'a'
// c
;

g()
import 'a'

// c
;

g()
import 'a'

// c

;[1].g()
export * from 'a'
// c
;

g()
export * from 'a'

// c
;

g()
export * from 'a'

// c

;[1].g()
export { a } from 'a'
// c
;

g()
export { a } from 'a'

// c
;

g()
export { a } from 'a'

// c

;[1].g()
export { a }
// c
;

g()
export { a }

// c
;

g()
export { a }

// c

;[1].g()
export default a
// c
;

g()
export default a

// c
;

g()
export default a

// c

;[1].g()
f()
// c
;

g()
f()

// c
;

g()
f()

// c

;[1].g()
a = b
// c
;

g()
a = b

// c
;

g()
a = b

// c

;[1].g()
throw a
// c
;

g()
throw a

// c
;

g()
throw a

// c

;[1].g()
debugger
// c
;

g()
debugger

// c
;

g()
debugger

// c

;[1].g()
if (a) f()
// c
;

g()
if (a) f()

// c
;

g()
if (a) f()

// c

;[1].g()
for (;;) f()
// c
;

g()
for (;;) f()

// c
;

g()
for (;;) f()

// c

;[1].g()
do {} while (a)
// c
;

g()
do {} while (a)

// c
;

g()
do {} while (a)

// c

;[1].g()
while (a) b
// c
;

g()
while (a) b

// c
;

g()
while (a) b

// c

;[1].g()
l: f()
// c
;

g()
l: f()

// c
;

g()
l: f()

// c

;[1].g()
import x = A.B
// c
;

g()
import x = A.B

// c
;

g()
import x = A.B

// c

;[1].g()
export import x = A.B

// c

;[1].g()
a = function () {}
// c
;

g()
a = function () {}

// c
;

g()
a = function () {}

// c

;[1].g()
export default a = b
// c
;

g()
export default a = b

// c
;

g()
export default a = b

// c

;[1].g()
declare let a, b
// c
;

g()
declare let a, b

// c
;

g()
declare let a, b

// c

;[1].g()
abstract class A { m()
// c
;

g }
interface A { m()
// c
;

g }
abstract class A { m()

// c
;

g }
interface A { m()

// c
;

g }
abstract class A { m(a): B
// c
;

g }
interface A { m(a): B
// c
;

g }
abstract class A { m(a): B

// c
;

g }
interface A { m(a): B

// c
;

g }
interface A { a
// c
;

g }
interface A { a

// c
;

g }
interface A { a: B
// c
;

g }
interface A { a: B

// c
;

g }
abstract class A { get a(): B
// c
;

g }
interface A { get a(): B
// c
;

g }
abstract class A { get a(): B

// c
;

g }
interface A { get a(): B

// c
;

g }
interface A { [a]: B
// c
;

g }
interface A { [a]: B

// c
;

g }
abstract class A { abstract m()
// c
;

g }
abstract class A { abstract m()

// c
;

g }
";

#[test]
fn an_empty_line_around_a_comment_in_front_of_a_semicolon_prints_once() {
    assert_matches_prettier(
        "semicolons.ts",
        BLANK_LINES_AROUND_COMMENTS_BEFORE_SEMICOLONS,
    );
}

const IGNORED_CLASS_MEMBERS: &str = "class A { a? // prettier-ignore
; b }
class A { a // prettier-ignore
; b }
class A { a: B // prettier-ignore
; b }
class A { a = 1 // prettier-ignore
; b }
class A { a? // prettier-ignore
: B; b }
class A { a! // prettier-ignore
: B; b }
class A { a /* prettier-ignore */ ?: B; b }
class A { static a? // prettier-ignore
; b }
class A { static  a // prettier-ignore
; b }
class A { a?; // prettier-ignore
 b }
interface A { a? // prettier-ignore
; b }
interface A { a? // prettier-ignore
: B; b }
interface A { readonly  a? // prettier-ignore
; b }
class A { declare a? // prettier-ignore
; b }
class A { accessor a // prettier-ignore
; b }
function f(a? // prettier-ignore
) {}
let a // prettier-ignore
: B;
type A = [a? // prettier-ignore
: B];
class A { [a] // prettier-ignore
; b }
class A { [a]  ? // prettier-ignore
; b }
class A { [ a ] = 1 // prettier-ignore
; b }
class A { static [ a]?: B // prettier-ignore
; b }
class A { accessor [a] // prettier-ignore
; b }
";

#[test]
fn an_ignored_class_member_keeps_its_marker_and_its_brackets() {
    assert_matches_prettier("ignored.ts", IGNORED_CLASS_MEMBERS);
}

#[test]
fn two_comments_around_the_end_of_a_loop_stay_apart() {
    assert_formats_to(
        "while.js",
        "do {} // one\nwhile (a); // two\nb();\n",
        "do {} while (a); // one\n// two\nb();\n",
    );
}

#[test]
fn a_comment_does_not_leave_its_method_or_its_import() {
    assert_formats_to(
        "method.js",
        "x = {\n  load\n  // from the cache\n  () {},\n};\n",
        "x = {\n  load() {\n    // from the cache\n  },\n};\n",
    );
    assert_formats_to(
        "method.js",
        "x = {\n  load\n  /* from the cache */\n  () {},\n  save,\n};\n",
        "x = {\n  load() {\n    /* from the cache */\n  },\n  save,\n};\n",
    );
    assert_formats_to(
        "import.ts",
        "type A = import(\n  \"a\"\n  // the local copy\n).B;\n",
        "type A = import(\n  \"a\"\n  // the local copy\n).B;\n",
    );
}

#[test]
fn an_ignore_comment_and_a_comment_behind_it_leave_the_first_statement_as_it_is() {
    assert_formats_to(
        "ignore.ts",
        "function f() // prettier-ignore\n/* c */ { a ( ); b ( ) }\nclass A { m(): T // prettier-ignore\n/* c */ { a ( ) } }\n",
        "function f() {\n  // prettier-ignore\n  /* c */ a ( );\n  b();\n}\nclass A {\n  m(): T {\n    // prettier-ignore\n    /* c */ a ( );\n  }\n}\n",
    );
}

#[test]
fn a_comment_around_the_end_of_a_type_assertion_settles() {
    assert_formats_to(
        "assertion.ts",
        "x = <T>(\n// k1\n// k2\na);\n",
        "x = <\n  T // k1\n>// k2\na;\n",
    );
}

#[test]
fn a_comment_of_several_lines_stays_in_front_of_the_dot() {
    for (source, expected) in [
        (
            "x = ((a // a\n .l as P) // b\n /* c\n */.e as P);\n",
            "x =\n  /* c\n   */ (\n    a // a\n    .l as P\n  ) // b\n  .e as P;\n",
        ),
        (
            "x = (a as D) // b\n /* c\n */.b satisfies C;\n",
            "x =\n  /* c\n   */ (\n    a as D\n  ) // b\n  .b satisfies C;\n",
        ),
        (
            "x = a // b\n /* c\n */?.b as C;\n",
            "x =\n  /* c\n   */ a // b\n  ?.b as C;\n",
        ),
        (
            "type T = A // b\n /* c\n */ .B extends C ? 1 : 2;\n",
            "type T =\n  A // b\n  /* c\n   */ .B extends C\n    ? 1\n    : 2;\n",
        ),
        (
            "type T = typeof a // b\n /* c\n */ .b extends C ? 1 : 2;\n",
            "type T =\n  typeof a // b\n  /* c\n   */ .b extends C\n    ? 1\n    : 2;\n",
        ),
    ] {
        assert_formats_to("input.ts", source, expected);
    }
}

#[test]
fn the_comments_around_the_parentheses_of_a_method_keep_their_order() {
    assert_matches_prettier(
        "input.ts",
        "class c {\n  a\n  /* one */\n  ()\n  /* two */\n  {}\n}\n",
    );
    for (source, expected) in [
        (
            "class c {\n  a\n  /* one */\n  /* two */\n  (): void\n  /* three */\n  {}\n}\n",
            "class c {\n  a /* one */ /* two */(): void /* three */ {}\n}\n",
        ),
        (
            "class c {\n  a\n  /* one */\n  // two\n  ()\n  // three\n  { b(); }\n}\n",
            "class c {\n  a() /* one */\n  {\n    // two\n    // three\n    b();\n  }\n}\n",
        ),
    ] {
        assert_formats_to("input.ts", source, expected);
    }
}

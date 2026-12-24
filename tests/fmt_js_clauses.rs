#![cfg(feature = "js")]

#[path = "support/prettier_options.rs"]
mod prettier_options;

use prettier_options::assert_matches_prettier;

const NESTED_PATTERNS_IN_SIGNATURES: &str = r#"declare function f({ a, it: { b } }: T, c: number): void;
declare function f(c: number, { a, it: { b } }: T): void;
class A { constructor({ a, it: { b } }: T, c); constructor(private x = { a: { b } }) {} set x({ a, it: { b } }) {} }
declare function f(this: Z, { a, it: { b } }: T): void;
declare function f(/* c */ { a, it: { b } }: T): void;
declare function f({ a, it: { b } }: T, ...d): void;
type A = { m: ({ a, it: { b } }: T, c) => void };
"#;

const LINE_COMMENTS_BEHIND_THE_PARENTHESIS_OF_SIGNATURES: &str = r#"interface A { <B, D = E<B>>( // é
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
"#;

const LINE_COMMENTS_IN_PARENTHESES_OF_OPERANDS: &str = r#"type A = | (// é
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
"#;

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

const COMMENTS_BEHIND_KEYWORDS: &str = r#"do {} // é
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
"#;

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

const COMMENTS_IN_HERITAGE_CLAUSES: &str = "class A extends // c
// d
B {a}
class A implements
// c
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
B {a}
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

#[test]
fn a_comment_leaves_a_heritage_clause_only_from_the_line_of_its_keyword() {
    assert_matches_prettier("heritage.ts", COMMENTS_IN_HERITAGE_CLAUSES);
}

const LINE_COMMENTS_ON_BOTH_SIDES_OF_AN_EQUALS_SIGN: &str = "class A { x // c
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
    assert_matches_prettier("values.ts", LINE_COMMENTS_ON_BOTH_SIDES_OF_AN_EQUALS_SIGN);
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

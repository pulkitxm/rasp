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

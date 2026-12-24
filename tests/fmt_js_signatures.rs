#![cfg(feature = "js")]

#[path = "support/prettier_options.rs"]
mod prettier_options;

use prettier_options::{assert_formats_to, assert_matches_prettier, assert_same};

const COMMENTS_IN_PARENTHESES_OF_UNIONS: &str = "type A = (
 // é
 | B
 | C
)[]
type D = ( /* one */ B | C)[]
type E = (// one
 /* two */ B | C)[]
type F = (
 // one
 | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb | Ccccccccccccccccccccccccccccccccccccccccccccccccccccccc)[]
type G = A & (
// one
B | C)
type H = (
 // one
 B | C)[\"a\"]
type I = keyof (
 // one
 | B
 | C
)
type J = [(
 // one
 B|C)?]
type K = (
// one
 A|B)[][]
let a: (
 // one
 B | C)[] = 1
";

const COMMENTS_IN_SIGNATURES: &str = "function a() // é
 : string {}
function b(c) // one
 : string { d() }
function e(f, ...g) // one
 : string { h() }
function i({j}) // one
 : string { k() }
const l = (m) // one
 : string => n
class O {
  p(q) // one
  : string { r() }
  s() // one
  : string {}
  t() /* one */: string { u() }
  v(w, x) /* one */: string {}
}
abstract class Y { abstract z() // one
 : string }
interface A {
  a(b) // one
  : string // two
  c() // one
  : B | C
  () // one
  : string
  new (d) // one
  : string
  e() /* one */: string
  () /* one */: string
}
declare function f() // one
: string
declare function g(h) // one
: string
function i2(): string // one
 {}
function j2(): string // one
 { k() }
const m2 = function () /* one */: string {}
";

const COMMENTS_BEHIND_ASYNC: &str = "async /* é */ (x) => x
async /* one */ x => x
async /* one */ (x, y) => x
async /* one */ (/* two */ x) => x
async /* one */ ({ a }) => x
async /* one */ (...x) => x
f(async /* one */ (x) => { x })
async /* one */ (x) => (y) => x
";

const COMMENTS_BEHIND_COLONS_OF_MEMBERS: &str = "interface A {
  a: // é
  string
  b?: // one
  { c: 1 }
  readonly d: // one
  () => void
  e: // one
  B.C<D>;
  f: // one
  | A | B
  g: // one
  A & B
  h: /* one */ string
  [k: string]: // one
  string
  i: // one
  (A | B)[]
}
type T = { a: // one
 string }
class J { a: // one
 string }
";

const NUMBERS_AS_KEYS: &str = "a = {'0': 1}
b = {'0': 1, b: 2, 'c': 3}
c = {'0': 1, 'b-c': 2}
d = {0: 1, 'b-c': 2}
e = {'1.5': 1}
f = {'1.50': 1}
g = {'0.0000001': 1}
h = {'100000000000000000000000': 1}
i = {0.0000001: 1, 'b-c': 1}
j = {100000000000000000000000: 1, 'b-c': 1}
k = {'01': 1}
l = {'1e3': 1}
m = {'999999999999999999': 1}
n = {'0'() {}, 'b': 2}
class O { '0' = 1; 'b' = 2 }
const {'0': p} = q
";

const MAPPED_TYPES: &str = "type A<T> = {
  [K in keyof T]: T[K] }
type B<T> = {
  -readonly [K in keyof T]-?: { a: T[K] }
}
function f(a: {
  [K in 'é' | 'b']: string
}): void {}
";

#[test]
fn a_comment_in_the_parentheses_of_a_union_stays_in_them() {
    assert_matches_prettier("unions.ts", COMMENTS_IN_PARENTHESES_OF_UNIONS);
}

#[test]
fn a_comment_between_the_parameters_and_the_return_type_prints_as_in_prettier() {
    assert_matches_prettier("signatures.ts", COMMENTS_IN_SIGNATURES);
}

#[test]
fn a_comment_behind_async_goes_to_the_first_parameter() {
    assert_matches_prettier("async.js", COMMENTS_BEHIND_ASYNC);
    assert_same(
        r#"{"endOfLine":"auto","arrowParens":"avoid"}"#,
        "async.js",
        COMMENTS_BEHIND_ASYNC,
    );
}

#[test]
fn a_line_comment_behind_the_colon_of_a_member_goes_behind_the_member() {
    assert_matches_prettier("members.ts", COMMENTS_BEHIND_COLONS_OF_MEMBERS);
}

#[test]
fn a_number_as_a_key_keeps_its_quotes_when_they_change_the_key() {
    for quote_props in ["as-needed", "consistent", "preserve"] {
        for name in ["keys.js", "keys.ts"] {
            assert_same(
                &format!(r#"{{"quoteProps":"{quote_props}"}}"#),
                name,
                NUMBERS_AS_KEYS,
            );
        }
    }
}

#[test]
fn a_mapped_type_follows_the_object_wrap_option() {
    assert_matches_prettier("mapped.ts", MAPPED_TYPES);
    assert_same(r#"{"objectWrap":"collapse"}"#, "mapped.ts", MAPPED_TYPES);
}

#[test]
fn a_comment_in_a_negative_literal_type_stays_without_parentheses() {
    assert_formats_to(
        "negative.ts",
        "type A   = - /* é */ 1 | - // one\n 2n\n",
        "type A =\n  | - /* é */ 1\n  | - // one\n 2n;\n",
    );
}

#[test]
fn a_comment_in_front_of_the_type_parameters_of_a_class_without_heritage_prints() {
    assert_formats_to(
        "class.ts",
        "export default abstract class A/* é */<T> {}\n",
        "export default abstract class A</* é */ T> {}\n",
    );
}

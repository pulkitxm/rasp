#![cfg(feature = "js")]

use std::path::Path;

#[path = "support/prettier_options.rs"]
mod prettier_options;

use prettier_options::{assert_formats_to, assert_matches_prettier, assert_same, format_stdin};

const LINE_COMMENTS_BEHIND_A_BRACKET: &str = "x = a.b(c, d).e[ // f
0].g();
x = a.b(c, d).e[ // f
h].g();
o.p[q].r(s)[ // t
0].u();
a[ // b
0].c();
a?.[ // b
0].c();
x = a.e[ // c
0];
";

const LONG_COMMENTS_BEHIND_NAMES_WITHOUT_VALUES: &str = "var a, b /*
c */
;(function () {})()
let d, e /**
 * f
 */
;[d]
export let g, h /*
i */ // j
;[g]
";

const LINE_COMMENTS_IN_FRONT_OF_A_GUARD: &str = "if (a) b() // c
;[1].forEach(d)
for (;;) b() // c
;[1].forEach(d)
while (a) if (b) c = 1 // d
;(1).forEach(e)
if (a) b(); else c() // d
;[1].forEach(e)
if (a) b // c
; else d // e
;
f
";

const SUPPRESSED_CATCH_PARAMETERS: &str =
    "try { a(); } catch (/* prettier-ignore */ { b  , c }) { d(b); }
try { a(); } catch (/* prettier-ignore */ e) { d(e); }
try { a(); } catch (
  // prettier-ignore
  {b  , c}) { d(b); }
try { a(); } catch (/* prettier-ignore */ e  :  any) { d(e); }
";

const COMMENTS_IN_A_TYPE_CAST: &str = "const a = /** @type {A} */ (
  /**
   * @param {b} c
   */
  (...args) => {
    d;
  }
);
x = /** @type {A} */ (
  /** b
   */
  { a: b }
);
x = /** b
   */
  { a: b };
";

const COMMENTS_BEHIND_A_COMPUTED_CALLEE: &str = "x = a[c](/* d */).e(f);
a.b.c[\"d\"](/* d */).e(f).g(h);
a.b.c[0](/* d */).e(f).g(h);
a.b.c[d](/* d */ e).e(f).g(h);
";

const COMMENTS_AROUND_AN_EMPTY_LAST_ARGUMENT: &str = "x.reduce((a, b) => { c; d }, /* one */ {});
x.reduce((a, b) => { c; d }, /* two */ []);
x.reduce((a, b) => { c; d }, {} /* three */);
x.reduce((a, b) => { c; d }, /* four */ e);
";

const COMMENTS_IN_FRONT_OF_TYPE_PARAMETERS: &str = "class A /* one */ <T> extends B {}
interface C/* two */ <T, U> {}
d/* three */ <T>(e);
new F/* four */ <T>(g);
";

const BLOCK_COMMENTS_AROUND_A_UNION: &str = "export type A = /**
 * one
 */ | \"b\" /**
 * two
 */ | \"d\";
type B = /** three
*/ \"b\" | \"d\";
type C = /** four */ | \"b\" | /** five */ \"d\";
";

const COMMENTS_IN_PARENTHESES_BEHIND_AN_EQUALS_SIGN: &str = "var functions = ( // one
'a' + \"b\");
v = ( // two
max - min > 4 * timeUnits.month || // three
max - min < 4 * timeUnits.month || c);
w = (( // four
(0, a.b)(c, d) && e));
";

const COMMENTS_AROUND_A_SEPARATOR: &str = "a()
/* one */
// two
; // three
b;
c()

// four
; /* five */ // six

d;
x = { e: true
/** seven */
, // eight

f: [g
// nine
, // ten

h] };
class I { j = 1
/* eleven */
; // twelve
k }
";

const COMMENTS_IN_DROPPED_PARENTHESES: &str = "(a
/* one */); b;
let c = (d
// two
);

e;
class F { g = (h
/* three */);
i }
";

const COMMENTS_BEHIND_A_NUMBER_IN_BRACKETS: &str = "this.aaaaaaaaaaaaaaaaaaaaaaaaaaaa[0 /* AAAAAAAAAAAAAAAAAAAA.Bbbbbbbbbbbbbbbbbbbbbbbb */] = false;
a[1 // two
].b.c(d).e();
";

const COMMENTS_BEHIND_A_HOLE: &str = "const [, // one
a, , b] = c;
const [ // two
, d] = c;
const [, /* three */ e] = c;
f = [ , , // four
g];
";

const UNION_COMMENTS: &str = "interface A {
  b?: // é
    | C[\"d\"] | undefined
  e: /* f
      * g */ string | undefined
  h(i: // j
    K | L): // m
    N | O
  p: // q
    R & S
  t: /* u */
    V
}
let w: x | Promise<y> /* z
  * a */ | void;
function b(c: // d
  \"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee\" | \"ffffffffffffffffffffffffffffffffffffffffff\") {}
";

const EMPTY_EXPORTS: &str = "export { /* é */ };
export {
  // a
  // b
};
export {} /* c */;
export { /* d */ } from \"e\";
";

const EMPTY_PARAMETERS: &str = "a(b, (
// é
) => {});
a(b, function ( /* c */
) { d });
a((
// e
) => { f }, 100);
useEffect((/* g */) => { h }, [i]);
useEffect(() => { j }, [/* k */]);
";

const EXPORTED_SIGNATURES: &str = "export declare function a(b: c): d /* é */ ;
export function e(b: c): d /* f
g */;
export function e(b) {}
export import h = i.j /* k */;
export default function l(b: c): d /* m */ /* n */;
export declare function o(b: c): d /* p */
q;
";

const COMMENTS_AROUND_TYPE_ANNOTATIONS: &str = "let é /* c */ : string = 1;
let é: /* c */ string = 1;
let é // c
 : string = 1;
let é: // c
 string = 1;
let é:
 // c
 string = 1;
let é
 // c
 : string = 1;
function f(a /* c */ : string, b: /* d */ string, c? /* e */ : string) {}
function f(a // c
 : string, b: // d
 string) {}
function f() /* c */ : string {}
function f(): /* c */ string {}
function f() // c
 : string {}
function f(): // c
 string {}
interface A { a /* c */ : string; b? /* d */ : string; c /* e */ ?: string; d: /* f */ string; f() /* g */ : string }
interface A { a // c
 : string; b? // d
 : string; d: // f
 string; f() // g
 : string; g(): // h
 string }
class A { a /* c */ : string; b? /* d */ : string; c /* e */ ?: string; d: /* f */ string; f() /* g */ : string }
class A { a // c
 : string; b? // d
 : string; d: // f
 string; f() // g
 : string {} g(): // h
 string {} }
const f = (a) /* c */ : string => 1;
const f = (a): // c
 string => 1;
type A = (a /* c */ : string) /* d */ => string;
type A = { [k /* c */ : string] /* d */ : string };
type A = { [k // c
 : string] // d
 : string };
let { a } /* c */ : string = 1;
let [ a ] // c
 : string = 1;
";

const COMMENTS_BEFORE_OPERATORS: &str = "x = é + // c
// d
b;
x = a // c
// d
+ b;
x = a + // c
b;
x = a +
// d
b;
x = a + /* c */
// d
b;
if (!(a && b // c
// d
|| c)) {}
x = a + // c
/* d */
b * // e
// f
g;
";

const COMMENTS_IN_MEMBER_CHAINS: &str =
    "é./* c */ strictEqual(a.toString('ucs2'), b.toString('ucs2'));
a /* c */ .strictEqual(b);
a. // c
 strictEqual(b);
a.
 // c
 strictEqual(b);
a(1)./* c */ y(b)./* d */ z(c)/* e */.d(e);
a./** c */ nextTick(b);
a. /* c
 d */ nextTick(b);
this.y += a./* c */ y.onEmit(this, 'y');
const aa = b.createServer /* c */ ();
a.disable /** c */
();
a.disable /** c */
(b);
a.b(c).d /** d */
(a);
";

const COMMENTS_BEHIND_CALLEES: &str = "var aa = require // é
('b');
var aa = createTweenData // c
('texture', 0, 0, 1, true);
aa = createTweenData // c
('texture', 0, 0, 1, true);
aa.b = a.createTweenData // c
('texture', 0, 0, 1, true);
aa = new Foo // c
(a);
const {
  bb,
} = require // c
('d');
const {
  bb,
} = d // c
('d');
function a() { return (0, b.c) // c
(d.e, f); }
";

const COMMENTS_BEHIND_ASSIGNMENT_OPERATORS: &str = "const a = this.b, c = // é
   d.e;
const c = // f
   d.e.g();
const c = // f
   d.e().g().h();
c = // f
   d.e;
c.g = // f
   d.e;
c.g = // f
   d.e(h);
const c = // f
   a[b]();
const c = // f
   !a.b();
var obj = makeObject(
  // f
);
x = { y: error(
        /* f
         * g */
      ) };
";

const COMMENTS_IN_FRONT_OF_COMPUTED_MEMBERS: &str = "a // é
[b]();
a.b // c
[c]();
a.b() // c
[c]();
x = a // c
[0].b();
x = a // c
[b].b(d);
";

const BROKEN_TYPE_CASTS: &str = "const expression = /** @type {Expression} */ (
  visit_assignment_expression(node, context, build_assignment) ?? context.next()
);
f(/** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa && bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb));
return_(/** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa + bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb).c);
x = /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa + bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb);
function g() { return /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb); }
y = { a: /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb) };
if (/** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb)) {}
z = () => /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb);
z = c && /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb);
z = !/** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb);
/** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb);
function g() { return /** @type {A} */ (a, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb); }
function g() { return /** @type {A} */ (<div>aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa <b>bbbbbbbbbbbbbbb</b></div>); }
x = /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa && { bbbbbbbbbbbbbbbbbbbbbbbbbbbb: 1, bbbbbbbbbbbbbbb: 2 });
x = /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ? bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb : cccccccccccccccccccccccc);
function g() { return /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ? bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb : cccccccccccccccccccccccc); }
x = /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ? bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb : cccccccccccccccccccccccc).foo;
x = /** @type {A} */ (await aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa(bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccccccc)).foo;
x = /** @type {A} */ (aaaaaaaaaaaaaaaaaa.bbbbbbbbbbbbbbbbbb().cccccccccccccccccc().dddddddddddddddd().eeeeeeeeeeeeeeeeeeee());
f(/** @type {A} */ (function () { a }));
f(a, /** @type {A} */ ({ aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: 1, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: 2, c }));
f(/** @type {A} */ ({ aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: 1, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb: 2, c }));
const { aaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbb } = /** @type {import('x').Foo} */ (await ccccccccccccccc(d));
x = [/** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb)];
x = /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb) || ccccccccccccccc;
x = ccccccccccccccc || /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb);
for (const a of /** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb)) {}
x = (/** @type {A} */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa || bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb))(c);
";

const COMMENTS_IN_FOR_HEADS: &str = "for (/* a */; b; c) {}
for (; /* a */; c) {}
for (; b; /* a */) {}
for (a; /* b */; /* c */) {}
for (; b; (c) /* d */) {}
for (/* a */;;) {}
for (/* a */ let a = 1; /* b */ b; /* c */ c /* d */) {}
";

const LINE_COMMENTS_BEHIND_BRACKETS: &str = "u.v().w(x)[y] // c
(d);
u.v().w(x)[y].z // c
(d);
new a[b] // c
(d);
a(\"b\") // c
(\"d\");
";

const COMMENTS_IN_FRONT_OF_A_TYPE_COMMENT: &str = "a = b;/** c *//** @type {T} */let d;
e = f;/** c *//** @type*/let g;
h = i;/**
 * c
 *//**
 * @type {T}
 */let j;
class A { b; /** c *//** @type {T} */d }
";

const TYPE_CASTS_THAT_START_WITH_PARENTHESES: &str = "a = /** @type {b} */ ((cccccccccccccccccccccccc && ddddddddddddddddddddddddddddddddd({}, eeeeeeeeeeeeeeee)) || {});
f(/** @type {b} */ ((cccccccccccccccccccccccc && ddddddddddddddddddddddddddddddddd({}, eeeeeeeeeeeeeeee)) || g));
a = /** @type {b} */ (/* c */ ((d) /* e */) /* f */ );
";

const COMMENTS_BEHIND_DEFAULT: &str = "switch (a) { default
: // c
b }
switch (a) { default: // c
// d
b }
";

const OWN_LINE_COMMENTS_IN_FRONT_OF_BRACKETS: &str = "a = _b
/* c */
[\"d\"];
a = _b
/* c */ [\"d\"];
_b.d()
/* c */
[\"e\"].f();
_b
// c
[\"d\"] = 1;
";

const COMMENTS_WITH_COMMENTS_AROUND_A_SEMICOLON: &str = "a
/* b */ // c
; // d
/* e */ f
";

const COMMENTS_BEHIND_NO_BREAK_SPACES: &str = "u = [v
// w
 , // x
y];
f(v
// w
 , // x
y);
a
// c
 ; // d
b;
a // c
 ; // d
b;
throw a // c
 ;
b;
x = [a // b
// c
 ];
f(a) // b
 // c
;
x = { a // b
 , // c
b }
a // b
 // c
 ;
d;
if (a) b // c
 ;
d;
while (a) b
// c
 ;
d;
x = /** @type {T} */ (a);
x = /* c */ (a, b);
type A = /* c */ (B | C)[];
async function f() { return a /* c */ ; }
for (;;) a // c
 // d
 ;
e;
";

const TYPE_CASTS_THAT_START_A_LINE: &str = "foo();
/** @type {T} */ (new B());
if (a) b;
/** @type {T} */ (await x);
foo();
/** @type {T} */ (b.c) = d;
foo();
/** @type {T} */ (b) = d;
foo();
/** @type {T} */ (b[c]) = d;
foo();
/** @type {T} */ (b.c) += d;
foo();
/** @type {T} */ (b)++;
foo();
/** @satisfies {T} */ (b)++;
foo();
/** @type {T} */ (b).c = d;
foo();
/** @type {T} */ (b).c();
foo();
/** @type {T} */ (b)`c`;
foo();
/** @type {T} */ (b) ? c : d;
foo();
/** @type {T} */ (b) + c;
foo();
/** @type {T} */ (class {}).c;
foo();
/** @type {T} */ (() => {});
foo();
/** @type {T} */ (typeof b);
foo();
/** @type {T} */ (a, b);
foo();
/** @type {T} */ (a = b);
foo();
/** @type {T} */ (import(\"a\"));
foo();
/** @type {T} */ ({ a } = b);
foo();
/** @type {T} */ (`a`);
foo();
/** @type {T} */ (function () {})();
foo();
/** @type {T} */ (/a/);
foo();
/** @type {T} */ (\"a\");
let a, b;
/** @type {[A, B]} */
[a, b] = c();
let a, b;
/** @type {[A, B]} */
[\"a\",\"b\"].forEach(g);
let a, b;
/** @type {[A, B]} */
`a`;
let a, b;
/** @type {[A, B]} */
+a;
let a, b;
/** c */
[a] = c;
let a, b;
/** @type {A} */ // c
[a] = c;
";

const CHAINS_WITH_TYPE_CASTS: &str = "a.b(/** @type {A} */ (c)).d().e();
a.b(c).d(/** @type {A} */ (c)).e();
a.b(/** @type {A} */ (c)).d();
a.b(c).d().e();
a.b(/** c */ (c)).d().e();
";

const COMMENTS_ABOVE_A_MEMBER: &str = "const v = config
  // c
  .value;
const v = config
  /* c */
  .value;
config
  // c
  .value.b;
config.b
  // c
  .value
  // d
  .e;
config
  // c
  .value = 1;
f(config
  // c
  .value);
config // c
  .value;
const v = config // c
  .value;
config
  // c
  .value();
config().b
  // c
  .value;
config
  // c
  ?.value;
config.
  // c
  value;
config!
  // c
  .value;
return_(a + config
  // c
  .value);
a = b ? config
  // c
  .value : d;
const f = () => config
  // c
  .value;
function f() { return config
  // c
  .value; }
function f() { throw config
  // c
  .value; }
function* f() { yield config
  // c
  .value; }
async () => { await config
  // c
  .value; }
`${config
  // c
  .value}`;
const v = config
  // c
  .value.b;
const v = config
  // c

  .value;
const v = config
  // c
  // d
  .value;
new (config
  // c
  .value)();
new config
  // c
  .value();
config
  // c
  .value++;
if (config
  // c
  .value) {}
a = [config
  // c
  .value];
a = { b: config
  // c
  .value };
class A { b = config
  // c
  .value }
config
  // c
  .value`a`;
for (const a of config
  // c
  .value) {}
a(b, config
  // c
  .value);
(config
  // c
  .value as B);
export default config
  // c
  .value;
({ ...config
  // c
  .value });
!config
  // c
  .value;
a = { b: config
  // c
  .value };
a = { b: config
  // c
  .value, d: 1 };
a = { b:
  // c
  value };
a = { b: config
  /* c */
  .value };
a = { b: x + config
  // c
  .value };
a = { b: f(config
  // c
  .value) };
a = { \"b\": config
  // c
  .value };
a = { [b]: config
  // c
  .value };
function f() { return this
 // c
 .id++; }
function f() { throw this
 // c
 .id++; }
function* f() { yield this
 // c
 .id++; }
function f() { return a
 // c
 [id]++; }
function f() { return a
 // c
 [id]; }
function f() { return a
 // c
 .b!; }
function f() { return a
 // c
 .b!++; }
function f() { return a
 // c
 ?.b.c; }
function f() { return a
 // c
 ?.b.c!; }
function f() { return a
 /* c */ .b++; }
function f() { return a /* c
 */ .b++; }
function f() { return a
 // c
 .b`x`; }
function f() { return a
 // c
 .b<c>; }
function f() { return [1, // d
2]
 // c
 .length; }
const v = /** @type {T} */ (config)
 // c
 .value;
x = foo(/* a */ 1)
 // c
 .value;
x = [1, // one
2]
 // c
 .length;
config // a
 // c
 .value;
config /* a */
 // c
 .value;
config
 /* c */ .value;
config
// c
.a
// d
.b;
config
// c
[value];
config[
// c
value];
x = config
// c
[value];
config
// c
[\"a\"];
config
// c
?.[a];
config
// c
[a + b];
config
// c
[value]();
x = (a ? b : c)
// c
.b;
x = import.meta
// c
.env;
x = (a
// c
).b;
x = config
// c
// d

.b;
x = config
/* a */
/* b */ .b;
x = config
// a
/* b */ .b;
x = (() => {
// q
a;
})
// c
.b;
function f() { return a /* c
 */ .b; }
function f() { return a /* c
 */ .b + 1; }
function f() { return a /* c
 */ .b = 1; }
function f() { return a /* c
 */ .b++; }
function f() { return a /* c
 */ ?.b; }
";

const COMMENTS_BETWEEN_SPECIFIERS: &str = "import {
 a,
 // section

 b } from \"a\";
import {
 a,
 /* section */

 b } from \"a\";
import {
 // section

 b } from \"a\";
import {
 a, // section

 b } from \"a\";
import {
 a,

 // section
 b } from \"a\";
export {
 a,
 // section

 b }
export {
 a,

 // section
 b } from \"c\";
import type {
 a,
 // section
 // d

 // e

 b } from \"a\";
import { a,
// prettier-ignore
b  as   c } from \"d\";
import { a,
// prettier-ignore

b  as   c } from \"d\";
export { a,
// prettier-ignore
b  as   c } from \"d\";
";

const COMMENTS_IN_FLATTENED_CHAINS: &str = "f(!(a && (b && c <= 57/*9*/)));
f(!(a && (b && c // 1
) && d));
if (a && (b && c // 1
)) {}
if (a && (b && c
// 1
)) {}
f(!(a && (b && c <= 57/*9*/)));
x = !(a && (b && c/*9*/));
x = !(a && (b || c/*9*/));
x = !(a && (b && c/*9*/) && d);
f(!(a && (b && (c) /*9*/)));
if (!(a && (b && (c === d) // 1
))) {}
f(!(a && (b && (c && d /*1*/) /*2*/)));
x = a && (b && (c && d /*1*/) /*2*/) && e;
";

const COMMENTS_BEHIND_JSX: &str = "x = (
 // b
 <A />
 // c
);
x = (
 <A /> // c
);
x = (
 <A />
 /* c */
);
return_((
 <A />
 // c
));
function f() { return (
 <A />
 // c
); }
const f = () => (
 <A />
 // c
);
x = a ? (
 <A />
 // c
) : b;
x = a && (
 <A />
 // c
);
x = (
 <></>
 // c
);
x = !(
 <A />
 // c
);
x = (
 <A />
 // c
).b;
x = b + (
 <A />
 // c
);
x = { a: (
 <A />
 // c
) };
x = <A b={(
 <A />
 // c
)} />;
f(b, (
 <A />
 // c
));
x = [(
 <A />
 // c
)];
export default (
 <A />
 // c
);
(
 <A />
 // c
);
(
 <A /> // c
);
class X { a = (
 <A />
 // c
); }
a.b = c = (
 <A />
 // c
);
a = (
 <A />
 // c
);
a = (
 <A />
) /* c */;
a = (
 <A />
) // c
;
a = (
 <A />
)
// c
;
a = <A /> // c
;
throw (
 <A />
 // c
);
const a = (<A />
 // c
), b = 1;
class X { a = (
 <A />
 // c
); }
class X { a = (b = (
 <A />
 // c
)); }
class X { a = (
 <A /> // c
) }
class X { a = (b, c /* c */); }
class X { a = (b = c /* c */); }
class X { a = (b = (c, d /* c */)); }
class X { a = () => (b = c /* c */); }
class X { a = () => (b, c /* c */); }
class X { a = () => (<A /> // c
); }
x = (<A />
 // c
) || b;
x = (<A /> // c
) || b;
x = (<A /> /* c */) || b;
x = (<A />
 // c
) + b;
x = b && (<A />
 // c
) && c;
x = b && (<A />
 // c
);
x = (<A />
// c
).b();
x = (<A />
// c
).b;
x = (<A />
// c
)[b];
x = (<A />
// c
)`a`;
x = (<A />
// c
) as B;
x = (<A />
// c
)!;
class X { a = (<A /> /* c */); }
class X { a = (<A />
/* c */); }
x = (<A />
// c
), b;
x = (<A />
// c
) ? b : c;
(<A />
// c
) ? b : c;
x = { ...(<A />
// c
) };
x = `${(<A />
// c
)}`;
x = await (<A />
// c
);
x = <A>{(<A />
// c
)}</A>;
x = typeof (<A />
// c
);
a = <B>x</B // c
>;
a = <B>{x}</B // c
>;
a = <B></B // c
>;
f(<B>x</B // c
>);
a = () => <B>x</B // c
>;
";

const COMMENTS_IN_FRONT_OF_ELSE: &str = "if (a) { b } /* c */
else if (c) { d }
if (a) { b } /* c */
else { d }
if (a) { b } /* c */ else if (c) { d }
if (a) { b } // c
else if (c) { d }
try { a } /* c */
catch (b) { c }
try { a } /* c */
finally { c }
try { a } /* c */ finally { c }
";

const COMMENTS_BEHIND_THE_LAST_PARAMETER: &str = "class A { f( // c
a) { b; } }
class A { constructor( // c
a) { b; } }
interface A { f( // c
a): void }
class A { constructor(a?: string/* c */ ); }
class A { constructor(a?: string/* c */ ) }
class A { f(a?: string/* c */ ); }
class A { f(a?: string/* c */ ): void; }
class A { constructor(a?: string/* c */, b: c /* d */ ); }
class A { constructor(a /* c */ ); }
class A { constructor(a /* c */ ) {} }
declare function f(a /* c */ );
declare function f(a /* c */ ): void;
interface A { f(a /* c */ ) }
interface A { new (a /* c */ ) }
interface A { (a /* c */ ) }
abstract class A { abstract f(a /* c */ ); }
class A { constructor(a /* c */ ) /* d */ ; }
class A { constructor(a, // c
); }
class A { f(a): void // c
; }
";

const COMMENTS_IN_THE_HEAD_OF_A_CLASS: &str = "class A extends B/* c */ <C> {}
class A extends B/* c */ <C, D> { a }
class A implements B/* c */ <C> {}
interface A extends B/* c */ <C> {}
class A extends B.// c
C {}
export class A /* c
* d */ extends B {}
export class A /* c
* d */ extends B<{ a: b }> { c }
";

const COMMENTS_BEHIND_A_PROPERTY_NAME: &str = "interface A { a // c
?: B | undefined; }
interface A { a // c
: B | undefined; }
interface A { a // c
/* d */: B | undefined; }
interface A { a /* d */: B | undefined; }
interface A { a /* d */?: B | undefined; }
interface A { [a /* d */]?: B | undefined; }
interface A { [a] /* d */?: B | undefined; }
interface A { a // c
// d
: B & { c: d }; }
interface A { a // c
: B }
interface A { a
// c
: B | C }
interface A { a?
// c
: B | C }
type A = { a // c
: B | undefined; b // d
: C }
";

const COMMENTS_IN_EMPTY_ARGUMENTS: &str = "test(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", async (/* c */) => { d; });
test(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", (/* c */) => { d; });
test(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", function (/* c */) { d; });
test(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", async () => { /* c */ d; });
test(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", async () /* c */ => { d; });
test(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", async (a /* c */) => { d; });
test(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\" /* c */, async () => { d; });
test(/* c */ \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", async () => { d; });
if (!a.b( // c
)) d;
a = !a.b( // c
);
a = !(a.b() // c
);
a = -a.b(c, // c
d);
a = !a.b(c /* d */);
a = !a.b(/* d */);
a = !{ /* d */ };
a = !a[ // d
b];
a = typeof a( // d
);
a = !function() { // d
};
a = !function() { // d
b }();
a = !(() => { // d
b })();
a = !new B(// c
);
a = b(...c( // d
));
a = await b( // d
);
";

const BLOCK_COMMENTS_BEHIND_A_TYPE_ARGUMENT: &str = "type A = B<{ c: d;
e: f; } /* g */>;
type A = B<{
 c: d; e: f; } /* g */>;
type A = B<{ c: d } /* g */>;
type A = B<{ c: d } /* g
*/>;
type A = B<C /* g
* h */>;
type A = B<C /* g */>;
type A = B<C, D /* g
* h */>;
class A extends B<C /* g
* h */> { d; }
a = b<C /* g
* h */>(d);
";

const COMMENTS_BEHIND_THE_PARENT_OF_JSX: &str = "f(a || <A /> // c
);
x = (a || <A /> /* c */) && b;
f(!<A /> // c
);
f(...<A />
// c
);
f(a = <A />
// c
);
f(await <A />
// c
);
f(a + <A />
// c
);
new A(b && <A />
// c
);
f(a, (b) => c && <A /> // c
);
function f(a = <A /> // c
) {}
function f() { return (a && <A />
// c
); }
x = (a = <A />
// c
);
switch (<A />
// c
) {}
(<A />
// c
), a;
a, (<A />
// c
);
class A { [(<A />
// c
)] = 1 }
switch (a) { case (<A />
// c
): b }
x = [(<A />
/* c */ ), b];
x = [(<A />
// c
), b];
x = [(<A /> // c
), b];
x = [b, (<A />
// c
)];
f((<A />
// c
), b);
x = { a: (<A />
// c
), b };
x = a || (<A />
// c
);
x = (<A />
// c
) || a;
x = a ? (<A />
// c
) : (<B />
// d
);
x = (<A />
// c
).b;
x = (<A />
// c
).b();
x = (<A />
// c
)[b];
x = (<A /> /* c
*/);
x = (<A /> /* c
*/) || b;
x = `${(<A />
// c
)}`;
x = <B a={(<A />
// c
)} />;
x = <B>{(<A />
// c
)}</B>;
x = (<A />
// c
) as b;
x = (<A />
// c
)!;
f(<A /> // c
);
f(<A />
// c
);
a((<A />
// c
));
throw (<A />
// c
);
function* f() { yield (<A />
// c
); }
async () => { await (<A />
// c
); }
export default (<A />
// c
);
class A extends (<A />
// c
) {}
a = (<A />
// c
);
a.b = c = (<A />
// c
);
const a = (<A />
// c
), b = c;
enum A { a = (<A />
// c
) }
import((<A />
// c
));
(<A />
// c
)`a`;
void (<A />
// c
);
typeof (<A /> // c
);
";

const COMMENTS_ABOVE_A_MEMBER_IN_ORDER: &str = "x = (
// p
a)
// c
.b;
f((
/* p */ a)
// c
.b);
(
// p
a)
// c
.b;
x = (/* p */ a)
// c
.b;
x = (
// p
a())
// c
.b;
x = a // p
/* c */
.b;
x = a // p
/* c */
[b];
x = a /* p */
/* c */
.b;
x = a // p
// c
.b;
x = a
/* c */ // d
.b;
x = a
/* c */ /* d */
.b;
x = a
/* c */ /* d */
// e
.b;
x = !(a
// c
.b);
x = -(a
/* c */
.b);
x = (/* c */ () => {})();
x = a. // q
b;
x = typeof a
// c
.b;
x = await a
// c
.b;
x = [a
// c
.b, d];
x = `${a
// c
.b}`;
";

const COMMENTS_IN_AN_OPTIONAL_CHAIN: &str = "x = !a
// c
?.b;
(a
// c
?.b)();
new (a
// c
?.b)();
x = (a
// c
?.b).d;
(/* c */ a?.b)();
(// c
a?.b)();
(/* c */ a?.b).d();
x = !(// c
a?.b);
x = !(/* c */ a?.b);
x = !(// c
a?.b());
x = !(/* c */ a?.());
(/* c */ a?.()).b;
(/* c */ a?.b).c;
(a?.b /* c */).c;
(a?.b // c
).c;
new (/* c */ a?.b)();
(/* c */ a?.b)`c`;
class A extends (/* c */ a?.b) {}
(/* c */ a?.b)!.c;
(
// c
a?.b).c;
f((/* c */ a?.b).c);
x = (/* c */ a?.b)();
await (/* c */ a?.b);
() => ({}
// c
.b);
new (a()
// c
.b)();
x = (/* a */ /* c */ a?.b).c;
/* z */ (/* c */ a?.b).c;
";

const COMMENTS_IN_AN_OPTIONAL_CHAIN_IN_JS: &str = "x = !(// c
a?.b);
x = !(a?.b // c
);
x = !(a?.b /* c */);
x = !(/* c */ a?.b);
x = !a
/* c */
?.b;
x = !(// c
a?.b());
x = !(/* c */ a?.());
(a?.b /* c */).c;
(a?.b // c
).c;
new (/* c */ a?.b)();
class A extends (/* c */ a?.b) {}
f((/* c */ a?.b).c);
x = (/* c */ a?.b)();
await (/* c */ a?.b);
() => ({}
// c
.b);
new (a()
// c
.b)();
x = (/* a */ /* c */ a?.b).c;
";

const COMMENTS_ABOVE_A_RETURNED_ASSIGNMENT: &str = "function f() { return a
// c
.b = 1; }
function f() { return (
// c
a = 1); }
function f() { return (
// c
a = 1, b); }
function f() { throw (
// c
a = 1); }
function f() { return (a = 1); }
function f() { throw a
// c
.b = 1; }
function f() { return ( /* c */ a = 1); }
";

const COMMENTS_AROUND_THE_COMMA_OF_A_SPECIFIER: &str = "import { a
// c
, // d
b } from \"a\";
export { a
// c
, // d
b } from \"a\";
import { a // c
, // d
b } from \"a\";
import { a, // d
b } from \"a\";
import { a
// c
, b } from \"a\";
import { a
// c
,
// d
b } from \"a\";
import { a
/* c */
, /* d */ b } from \"a\";
import { a, // d
b } from \"a\";
import { a
// c
, // d
b } from \"a\";
import { a
, // d
b } from \"a\";
import { a
// c
, // d
} from \"a\";
import { a
// c
, // d
b // e
, c } from \"a\";
import { a
// c
// c2
, // d
b } from \"a\";
import { a
// c
, /* d */
b } from \"a\";
import { a
// c
, /* d */ b } from \"a\";
import z, { a
// c
, // d
b } from \"a\";
f([a
// c
, // d
b]);
x = { a
// c
, // d
b };
import { type a
// c
, // d
b } from \"a\";
export { a as x
// c
, // d
b as y };
enum A { a
// c
, // d
b }
";

const COMMENTS_BEHIND_THE_LAST_MEMBER_OF_A_UNION: &str = "type A = (L | M // c
)[];
type A = (L | M // c
)[\"d\"];
type A = keyof (L | M // c
);
type A = keyof (L | null // c
);
type A = (L | null // c
)[];
type A = (L | null
// c
)[];
type A = (L | M
// c
)[];
type A = (L | M /* c */)[];
type A = (L | M // c
)[] | N;
type A = N & (L | M // c
);
type A = N | (L | M // c
);
type A = keyof (L // d
| M // c
);
type A = keyof (L | /* e */ M // c
);
type A = [(L | M // c1
)?];
type A = keyof (LLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLL | MMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMM // c
);
type A = (L | M // c1
// c2
)[];
type A = unique (L | M // c1
);
type A = readonly (L | M // c1
)[];
type A = N & (L | null // c
);
type A = (L | null /* c */)[];
type A = N | (L | null // c
)[];
type A = (L | null // c
)[\"d\"];
type A = N & (L | null /* c */);
let a: (L | null // c
)[];
let a: ({ b: c } | null // c
)[];
type A = readonly (L | null // c
)[];
type A = keyof (L | M // c1
// c2
);
type A = [(L | M // c1
// c2
)?];
type A = keyof (L | M /* c1 */
// c2
);
type A = keyof (L | M
// c2
);
type I = keyof (A | B // c
);
type I = (A | B // c
)[\"d\"];
type I = [(A | B // c
)?];
";

const TYPE_CASTS_BEHIND_A_LABEL: &str = "/** @type {T} */ (a // d
// c
).d;
lab:
/** @type {T} */ (b).c();
lab: /** @type {T} */ (b).c();
lab: /** @type {T} */ (b).c;
lab: /** @type {T} */ (b);
";

const COMMENTS_IN_A_CLOSING_TAG: &str = "x = <A>b</
/* c
 */
A>;
f(<A>b</
/* c
 */
A>);
x = <G><H></H></
/**
 * a
 */
G>;
";

const SUPPRESSION_COMMENTS_BEHIND_JSX: &str = "f(<A />
// prettier-ignore
);
export default (<A />
// prettier-ignore
);
function f() { return (<A />
// prettier-ignore
); }
x = [(<A />
// prettier-ignore
)];
";

const COMMENTS_IN_DEFAULT_VALUES: &str = "function f(a = // c2
b.c) {}
function f(a = // c2
b) {}
function f(a =
// c2
b) {}
function f(a =
// c2
b // c1
.c) {}
let { a = // c2
b.c } = d;
let { a =
// c2
b.c } = d;
";

const COMMENTS_IN_FRONT_OF_A_SEPARATOR: &str = "f();
/** a */// x
g();
f();
/** a
*/// x
g();
f(); /** a
*/// x
g();
f(); /** a
*/// x
/* b */ g();
f(); /* a */ // x
g();
f()

/** a */// x
g();
{ f(); } /** a
*/ // x
g();
f()
; /** a */
/** b */

;// x
g();
f()
; /** b */

;// x
g();
f()
/** b */

;// x
g();
f();
/** b */
;// x
g();
[115
/* s */, // x
 101 /* e */];
[115 /* s */, // x
 101 /* e */, // y
];
[115
/* s */, 101 /* e */, // y
];
[115
/* s */, // xyz
 b /* e */];
[115
/* s */, // ㄴ
 b /* e */];
[115
/* s */, // ㄴ
 101 /* e */];
[115
// r
/* s */, // x
 101 /* e */];
f(a
/* s */, // x
b /* y */);
x = { a
/* s */, // x
b /* y */ };
x = { a: b
/* s */, // x
c /* y */ };
function f(a
/* s */, // x
b /* y */) {}
class A { a
/* s */; // x
b /* y */ }
f()
/* s */; // x
g(); // y
a, b
/* s */, // x
c;
let a = 1
/* s */, // x
c /* z */ = 1; // y
import { a
/* s */, // x
c } from \"d\"; // y
f(a)
/* s */; /* t */ // x
g(); // y
f(a) /* r */
/* s */; // x
g(); // y
[[a
/* s */], // x
 b, c /* d */];
[a
/* s */, // x
 [b /* e */, /* f */], c /* d */];
[a
/* s */, // x
];
[a
/* prettier-ignore */, // x
 b  +  c, d];
f()
/* prettier-ignore */; // x
 b  +  c;
[a
/* s */, // x
 (b, c), d];
f(a
/* s */, // x
 function () { // t
 b; });
f(a
/* s */, // x
 (b) => { // t
 b; });
f(a
/* s */, // x
 function () {
 b; });
f(a
/* s */,\x20
 function () { // t
 b; });
[a
/* s */, // x
 function () { // t
 b; }];
[a
/* s */, // x
 function () {\x20
 b; }];
f(a
/* s */, // x
 { b // t
 });
f(a
/* s */, // x
 b(// t
 d));
f(a
/* s */, // x
 (// t
 d) => {});
";

const BLOCK_COMMENTS_BEHIND_AN_EQUALS_SIGN: &str = "a = /* s */
b;
a = /* s */
b();
a = /* s */
b + c;
a = /* s */
function () {};
a = /* s */
{b: 1};
a = { b: /* s */
{c: 1} };
a = { b: /* s */
[1] };
a = { b: /* s */
c };
a = { b: /* s */
c() };
a += /* s */
{c: 1};
a = /* s */
`b`;
a = /* s */
b`c`;
a = /* s */ /* t */
{b: 1};
a = /* s */ // t
{b: 1};
a = /** s */
{b: 1};
a = /** s */
b;
a = /** s */
{ b: 1,
c: function () { d; } };
a = /* s */

{b: 1};
a = // s
b;
a = // s
[1];
let a = // s
{ b: 1 };
let a = /* s */
() => {};
let a /* s */ =
{ b: 1 };
let a = /** @type {T} */
{ b: 1 };
let a = /** @type {T} */
({ b: 1 });
let a = /* s */
class {};
type A = /* s */
{b: 1};
type A = /* s */
{b: 1} & C;
type A = /* s */
C;
type A = /* s */
[C];
type A = /* s
*/
{b: 1};
a =
/* s */
{b: 1};
a = /* s */
/* t */
{b: 1};
a = /* s */ /* t
*/
{b: 1};
a /* s */
= {b: 1};
a /* s */ = /* t */
{b: 1};
a = /* s */
{
b: 1};
a = b = /* s */
{b: 1};
let a: { b: 1 } = /* s */
{b: 1};
a.b = /* s */
[
1, 2];
module.exports = /* s */
{ a, b: function () { c; } };
const a = /* html */
`<a>
</a>`;
const aaaaaaaaaaaaaaaaaaaaaaaaaaaa = /* sssssssssssssssssssss */
{bbbbbbbbbbbbbbbbbbbbbbbb: 1, c: 2};
const aaaaaaaaaaaaaaaaaaaaaaaaaaaa = /* sssssssssssssssssssss */
`bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb`;
const aaaaaaaaaaaaaaaaaaaaaaaaaaaa = /* sssssssssssssssssssss */
{bbbbbbbbbbbbbbbbbbbbbbbb: 1, cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc: 2};
";

const BLOCK_COMMENTS_BEHIND_A_CLASS_PROPERTY_NAME: &str = "class A { b = /* s */
{c: 1} }
class A { b = /* s */
c }
class A { b: T = /* s */
c }
class A { static b = /* s */
c.d(); }
class A { accessor b = /* s */
c }
class A { b = /* s
*/
c }
class A { b = /* s */ /* t */
c }
class A { b = /** s */
c }
class A { b /* r */ = /* s */
c }
class A { b =
/* s */
c }
class A { [b] = /* s */
c }
class A { b? = /* s */
c }
class A { @d b = /* s */
c }
class A { b = /* s */

c }
class A { b = /* s */
() => {} }
class A { b = /* s */ c }
";

const LINE_COMMENTS_RIGHT_BEHIND_AN_OPERAND: &str = "x = (a||b// If
)<=0;
x = (a||b// If
)<=c;
x = (a||b// If
)+c;
x = (a||b// If
)==c;
x = (a||b// If
)&&c;
x = (a||b// If
)<=c || d;
x = a// If
<=c;
if (a// If
<=c) {}
if ((a
)// If
<=c) {}
if ((a||b
)// If
<=c) {}
if ((a||b
// If
)<=c) {}
if ((a||b
/* If */
)<=c) {}
if ((a||b /* If */
)<=c) {}
if ((a()// If
)<=c) {}
if ((await a// If
)<=c) {}
return_((a// If
) in c);
return_((a||b// If
).b <= c);
return_((a||b).b// If
 <= c, d);
(a||b // If
) <= c;
(a||b // If
) <= c + e;
while((a||b // If
) - 1);
if((a||b// If
)<=0){}
if(!((a||b// If
)<=0)){}
x = (a||b// If
)<=0;
f((a+b// If
)<=0);
f((a// If
)<=0);
f((a+b/* If */
)<=0);
f((a+b
// If
)<=0);
f((a+b
/* If */)<=0);
f((a||b// If
)&&0);
if((a||b// If
)&&0) {}
if((a||b&&c// If
)&&0) {}
f((a&&b// If
)&&0);
f((a+b// If
)<=0 // t
);
f((a+b// If
)<=0 && c);
f((a+b// If
) in c);
var a = b && (a.c(\"|=\")==-1)// some
;// TODO:
// if we
f();
var a = b && (a.c(\"|=\")==-1)// some
;// TODO:
f();
var a = b // some
;// TODO:
// if we
f();
return (a && (b == c)// some
); // TODO:
// if we
f();
{ return (a && (b == c)// some
);// TODO:
 }
function g() { return (a && (b == c)// some
);// TODO:
 }
function g() { return (a && (b == c)// some
);// TODO:
  // if we
f(); }
throw (a && (b == c)// some
);// TODO:
  // if we
f();
class A { a() { b; } /** a
*/// These
  /* b *//** c
   */ b() {} }
class A { a() { b; } /** a
*/// These
  /* b *//** c
   */ }
class A { a() { b; } /** a
*/// These
\x20
   b;  }
class A { a() { b; }  /* a */// These
\x20
   b;  }
f(); /** a
*/// These
  /* b *//** c
   */ g();
class A { a() { b; } /** a
*/// These
  /* eslint-disable */ b() {} }
class A { a() { b; } /** a
*/// These
  /* eslint-disable */ b() {} c() {}}
x = a// If
<=c;
x = a // If
<=c;
x = a // If
<= c;
x = a // If
< c;
x = a // If
  + c;
x = a // If
  && c;
x = a // If
  << c;
";

const COMMENTS_AT_THE_END_OF_A_METHOD_WITHOUT_A_BODY: &str = "class A { f(a /* c1 */) /* c2 */; }
abstract class A { abstract f(g /* prettier-ignore */): void; }
class A { f(a /* c1 */); b; }
class A { f(a // c1
); b; }
class A { f(a /* c1 */) // c2
: T; }
class A { f(a /* c1 */): T // c2
; }
";

const COMMENTS_IN_FRONT_OF_EMPTY_PARENTHESES: &str = "x = !a /* c */();
x = typeof a /* c */();
x = !new B /* c */();
x = !a // c
();
x = !a(/* c */);
x = !a(b /* c */);
x = !a.b /* c */(b);
x = !a /* c */ /* d */(b /* e */);
x = !(a() /* c */);
";

const COMMENTS_BEHIND_PARENTHESISED_JSX: &str = "f((<b /> /* a */) /* c */);
f((<a /> /* c1 */) /* c2 */, b);
x = [(<a /> /* 1 */) /* 2 */, b];
x = (<a /> /* 1 */) /* 2 */ || d;
x = (<a /> /* 1 */) /* 2 */ .d;
x = [(<a /> /* 1 */) // 2
, b];
x = {b: (<a /> /* 1 */) /* 2 */, c};
class A { b = (<c /> /* c
*/); }
class A { b = (<c /> /* c */); }
class A { b = (<c /> // c
); }
class A { b = (<c />
// c
); }
x = (<a><b /></a> /* c */);
class A { x = (<a><b /></a> /* c */); }
const x = (<a><b /></a> /* c */);
throw (<a><b /></a> /* c */);
function f() { return (<a><b /></a> /* c */); }
x = <b /> /* c */;
class A { b = (<c /> /* c */); }
class A { b = (<c><d /></c> /* c */); }
class A { b = <c><d /></c> /* c */; }
x = <c><d /></c> /* c */;
export default (<b><c /></b> /* c */);
(<b><c /></b> /* c */);
(<b /> /* c */);
x = () => (<b><c /></b> /* c */);
x = (<b /> // c
);
x = (<b><c /></b> // c
);
class A { b = (<aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbb /> /* ccccccccccccccccccc */); }
class A { b = (<b><c /></b> /* c
*/); }
class A { b = (<b><c /></b>
/* c */); }
class A { b = c = (<d /> /* c
*/); }
class A { b = c = (<d><e /></d> /* c */); }
class A { b = () => (<d><e /></d> /* c */); }
f(<d><e /></d> /* c */);
x = <d><e /></d> /* c */;
";

const COMMENTS_IN_AN_OPTIONAL_CHAIN_OF_A_PROPERTY: &str = "x = { a: b
// c
?.d };
x = { a: b
// c
?.d() };
x = b
// c
?.d;
x = { a: b
/* c */
?.d };
x = { a: b?.c
// c
.d };
class A { a = b
// c
?.d }
x = { a // c2
: b?.c };
";

const BLOCK_COMMENTS_IN_FRONT_OF_A_LINE_COMMENT: &str = "x = { a: b
// c
.d };
x /* c1 */ // c2
= [a];
x = { a /* c1 */ // c2
: b?.c };
x = { a /* c1 */ // c2
: b.c };
x = { a /* c1 */ // c2
: b };
x = { a /* b */ /* c */
: d };
x = { a /* b */ /* c */: d };
";

const IGNORED_TYPES_OF_PROPERTIES: &str = "interface A { a: // prettier-ignore
B }
";

const BLOCK_COMMENTS_BEHIND_A_COMMA: &str = "[a // r
 // t
, /* q */
 b];
f(a // r
 // t
, /* q */
 b);
[a // r
 // t
, // q
 b];
[a // r
, /* q */
 b];
let a // r
 // t
, /* q */
 b;
";

const COMMENTS_ON_BOTH_SIDES_OF_AN_EQUALS_SIGN: &str = "a /* s */ = /* t */
{b: 1};
module.exports /* s */ = // t
{ a };
class A { a /* s */ = /* r */
b; }
class A { a // r
 = b; }
";

const COMMENTS_BEHIND_A_CHECK_FOR_A_PRIVATE_NAME: &str = "x = #a in b /* c */ in d;
x = #a in b /* c */ < d;
x = #a in b < // c
 d;
";

const COMMENTS_IN_A_NULLABLE_TYPE: &str = "type A = (/* c
 x */ B /* d */ | null)[];
type A = (/* c
 x */ B | null // d
)[];
type A = (/* c
 x */ B | /* d */ null)[\"c\"];
type A = (/* c
 x */ B | null)[];
";

const COMMENTS_ABOVE_THE_PARENTHESES_OF_NEW: &str = "a = new B
// c2
();
const agent = new Agent /* c */ // c1
 // c2
();
a = new B(// c
);
new a.b

// c1

();
new a

// c1

();
";

const EMPTY_LINES_AROUND_A_COMMENT_ABOVE_PARENTHESES: &str = "new a.b

// c1

();
a

// c1

();
new a

// c1

();
";

const COMMENTS_BEHIND_A_CALLEE_IN_PARENTHESES: &str = "(a
// c2
) /* c3
 x */ ();
f // c1
 /* c2 */ <A>();
a.b // c1
 /* c2 */ ();
(a
// c2
) /* c3 x */ ();
new (a
// c2
) /* c3 x */ ();
";

const TYPE_CASTS_WITH_LONG_MEMBERS: &str = "/** @type {JavascriptModuleBuildInformation} */ (parser.state.module.buildInformation.ofTheWholeModule.andMore).usesRequire = true;
new (/** @type {JavascriptModuleBuildInformation} */ (parser.state.module.buildInformation.ofTheWholeModule.andMore))(b);
/** @type {JavascriptModuleBuildInformation} */ (parser.state.module.buildInformation).usesRequire = true;
";

const COMMENTS_AROUND_NEW_WITHOUT_ARGUMENTS: &str = "a = /* c1
 x */  new B
// c2
();
a = /* c1 */ new B
// c2
();
a = new // c1
 B
// c2
();
a = new B
// c1
/* c2 */
();
a = new B.c // c0
// c1
();
a = new B<C>
// c1
();
a
/* c1
 x */  = new B
// c2
();
new (a()
// c1
) // c2
();
";

const TYPE_CASTS_BEHIND_A_LOGICAL_OPERATOR: &str = "const state =
   this.state_ ||
   /** @type {?} */ ({
       layer: this,
managed: managed === undefined ? true : managed,
    });
state = this.state_ && /** @type {?} */ ({ layer: this, managed: managed === undefined ? true : managed });
x = a || /** @type {T} */ ([b, c, dddddddddddddddddddddddddddddd, eeeeeeeeeeeeeeeeeeeeeeeeeeee]);
if (a || /** @type {T} */ ({ b, c, dddddddddddddddddddddddddddddd, eeeeeeeeeeeeeeeeeeeeeeeeeeee })) f;
";

const TERNARIES_IN_A_TYPE_CAST: &str = "f(a ? { b } : /** @type {T} */ (isBlock ? block : info.as === EMBEDDED ? embedded : sheettttttttttttttttttttt));
x = a ? { b } : /** @type {T} */ (isBlock ? block : info.as === EMBEDDED ? embedded : sheettttttttttttttttttttt);
x = /** @type {T} */ (a ? b : c) ? d : /** @type {T} */ (e ? f : ggggggggggggggggggggggggggggggggggggggggggggg);
x = a ? /** @type {T} */ (e ? f : ggggggggggggggggggggggggggggggggggggggggggggg) : b;
";

const ARROWS_BEHIND_A_COMMENT_IN_A_CHAIN: &str = "const joinError = (error) =>
 /**
  * @param {items} items
  */(items, {   red,yellow})=>joinLabeledError(error?red(\"ERROR\"):yellow('WARNING'), items);
const joinError = (error) =>
 /** @param {items} items */(items, {   red,yellow})=>joinLabeledError(error?red(\"ERROR\"):yellow('WARNING'), items);
const j = (error) => /* c */ (items) => a;
const j = (error) =>
/* c
 */ (items) => a;
";

const COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_PROPERTY: &str = "class A { a // 1
= // 2
b + c; }
class A { a // 1
= // 2
b.c(d); }
class A { a // 1
= b + c; }
class A { a /* 1 */
= /* 2 */
b; }
class A { a /* 1 */
= /* 2 */
b + c; }
";

const NESTLED_TYPE_COMMENTS: &str = "/**
 *//**
 * @type {T}
 */([b]).c();
/** @type {T}
 *//**
 * d
 */([b]).c();
x = /** a
 *//**
 * @type {T}
 */([b]).c;
x = /** @type {T}
 *//**
 * d
 */([b]).c;
x = /** @type {T}
 *//** d */([b]).c;
x = /** @type {T} *//** d */([b]).c;
x = /** @type {T} */ /** d */([b]).c;
";

const ARROW_CHAINS_WITH_COMMENTS_AS_ARGUMENTS: &str = "f((error) => /* c */ (itemssssssssssssssssssssssssssssssss) => (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) => { a });
f((error) => /* c */ (itemssssssssssssssssssssssssssssssss) => (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) => a.b);
f((error) => (itemssssssssssssssssssssssssssssssss) => /* c */ (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) => { a });
f((error) => /* c */ (items) => /* d */ (aaaaaaaaa) => { a });
f((error) => /* c
 x */ (items) => (aaaaaaaaa) => { a });
f(b, (error) =>\x20
/* c */
(items) => (aaaaaaaaa) => { a });
f((error) => // c
(items) => (aaaaaaaaa) => { a });
f((error) => /* c */ (items) => (aaaaaaaaa) => { a }, b);
f((error) => /* c */ (items, bbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccccccc, ddddddddddd) => { a });
f((error) => /* c */ ({items, bbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccccccc, ddddddddddd}) => { a });
f((error) => /* c */ // d
(items) => (aaaaaaaaa) => { a });
f((error) => (items) => (
/* c */
aaaaaaaaa) => { a });
";

const LINE_COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_PROPERTY: &str = "class A { a // 1
= // 2
b.c(d); }
";

const JSX_IN_A_TYPE_CAST: &str = "f(b && /** @type {T} */ (<div aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa>looooooong</div>));
";

const IGNORED_LEFT_SIDES_OF_A_LOOP: &str = "for (const { a, b }
// prettier-ignore
 of c) d;
for (const { a,   b }
// prettier-ignore
 of c) d;
for (const { a, b } // prettier-ignore
 of c) d;
for (const { a, b }
// c
 of c) d;
for (const { a,  b } /* prettier-ignore */ of c) d;
for (/* d */ a  .b /* prettier-ignore */ in c) d;
for (const a /* c */
// prettier-ignore
in c) d;
for (a[of]
// prettier-ignore
 of [b]) {}
for await (const [a,b  = {c:   1}] // prettier-ignore
of /* c */ d) d;
for (const {a,  /* d */  b} // prettier-ignore
of d) d;
";

const COMMENTS_BEHIND_NEW_WITHOUT_ARGUMENTS: &str = "new (Foo
// c1
);
// Next: load data
const x = 1; // one
load(y);
x = [new (Foo
// c1
), /* c2 */ b, /* c3 */ (c)];
new (Foo
// c1
);
f(new (Foo
// c1
));
";

const TYPE_CASTS_IN_JSX_CONDITIONALS: &str = "x = a ? <b /> : /** @type {T} */ (c ? <d /> : <e />);
x = a ? /** @type {T} */ (c ? <d /> : <e />) : <b />;
x = a ? <b /> : c ? <d /> : /** @type {T} */ (e ? <f /> : <g />);
";

const BRACKETS_OF_NEW: &str = "abc = new B // 1
// 2
<C>();
abc = new B // 1
<C>();
abc = new B // 1
<C, D>();
abc = new B /* 1 */ <C>();
abc = new B // 1
// 2
<C>(d);
abc = new B<C>
/* 1 */
();
abc = new B<C>
/* 1 */
(d);
abc = new B<C>
// 1
(d);
abc = new B<C>
/* 1 */ ();
abc = new B<C> /* 1 */ ();
abc = new B<C> /* 1 */\x20
();
abc = new B<C, D>
/* 1 */
();
abc = new B<C, D>
// 1
();
abc = new B<{a: C}>
// 1
();
abc = new B<C[]>
// 1
();
abc = new B<\"a\">
// 1
();
abc = new B<typeof a>
// 1
();
abc = new B<string>
// 1
();
abc = new B<a.C>
// 1
();
abc = new (b(c))
// 1
();
abc = new (b())
// 1
();
abc = new (b[0])
// 1
();
abc = new (b[\"a\"])
// 1
();
abc = new (b[c])
// 1
();
abc = new (b[c].d.e)
// 1
();
abc = new b.c.d
// 1
();
abc = new (a || b)
// 1
();
abc = new (a!)
// 1
();
abc = new this.a
// 1
();
abc = new (class { })
// 1
();
abc = new (class A extends B<C, D> { a })
// 1
();
abc = new (function() { })
// 1
();
abc = new (a`b`)
// 1
();
abc = new (a`${b}`)
// 1
();
abc = new (new b())
// 1
();
abc = new (new b(c).d)
// 1
();
new B<C>
/* 1 */
();
new B<C>(
/* 1 */
);
new B<C>
/* 1 */
(/* 2 */);
new (B<C>
/* 1 */
);
";

const IGNORE_COMMENTS_BEHIND_JSX_IN_PARENTHESES: &str =
    "function f() { return ((<a /> /* c1 */) /* prettier-ignore */ // c3
); // c4
}
function f() { return (<a /> // prettier-ignore
); // c4
}
function f() { return (<a /> // c1
); // c4
}
function f() { return (<a /> /* c1 */ // c3
); // c4
}
function f() { return (<a /> /* prettier-ignore */ // c3
);
}
function f() { return ((<a />) /* prettier-ignore */ // c3
); // c4
}
function f() { return ((<a /> /* c1 */) // c3
); // c4
}
f(<A />
// prettier-ignore
);
export default (<A />
// prettier-ignore
);
function f() { return (<A />
// prettier-ignore
); }
x = [(<A />
// prettier-ignore
)];
x = (<A />
// prettier-ignore
) || b;
f((<A /> /* c1 */
// prettier-ignore
), b);
";

const IGNORED_LEFT_SIDES_IN_PARENTHESES: &str = "for ((async) /* prettier-ignore */ of d) e;
for ((let) /* prettier-ignore */ of d) e;
for (/** @type {T} */ (a) /* prettier-ignore */ of d) e;
for ((a  .b) /* prettier-ignore */ of d) e;
";

const IGNORED_EXPRESSIONS_ON_SEVERAL_LINES: &str = "foo(/* prettier-ignore */ a(b,
 c), dddddd);
x = [/* prettier-ignore */ a(b,
 c), dddddd];
foo(a, /* prettier-ignore */ a(b,
 c));
x = { /* prettier-ignore */ a: a(b,
 c), d };
if (/* prettier-ignore */ a(b,
 c) && dd) {}
";

const JSX_IN_TYPE_CASTS: &str = "x = a ? /** @type {T} */ (c ? <d /> : <e />) : // c1
// c2
 null;
x = a ? /** @type {T} */ (c ? <d /> : <e />) : null;
x = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ? /** @type {T} */ (b ? <d /> : <e />) : ccccccccccccccccccccccccccccccc;
x = a ? /** @type {T} */ (<d />) : // c1
 null;
x = a ? b : /** @type {T} */ (c ? <d /> : <e />);
";

const IGNORE_COMMENTS_BEHIND_PARAMETERS: &str = "function f /* prettier-ignore */ (a,   b) {}
function f(a,   b) /* prettier-ignore */ {}
function f(a,   b): /* prettier-ignore */ C<d,   e> {}
function f(a,   b): C<d,   e> /* prettier-ignore */ {}
class A { m(a,   b) /* prettier-ignore */ {}
 n(a,   b): // prettier-ignore
 c {} }
interface A { m(a,   b): // prettier-ignore
 c<d,   e>; n: (a,   b) => // prettier-ignore
 c }
class A { a<B>(c: D): // prettier-ignore
 E {} }
";

const IGNORED_CONDITIONS: &str = "if (a( // c1
) /* prettier-ignore */  /* c3 */
) b;
if (a(
) /* prettier-ignore */
) b;
if (a  .b /* prettier-ignore */
) b;
if (a(// c1
) /* c3 */
) b;
if (a  .b(b,
c) /* prettier-ignore */ ) b;
while (a  .b(b,
c) /* prettier-ignore */ ) b;
if ((a,   b) /* prettier-ignore */) c;
if ((a,   b /* prettier-ignore */)) c;
if (/** @type {T} */ (a  .b) /* prettier-ignore */) c;
if (!(a   ||  b) /* prettier-ignore */) c;
do {} while (a  .b /* prettier-ignore */);
for (const a of b  .c /* prettier-ignore */) {}
if (a  .b
// prettier-ignore
) c;
";

const IGNORE_COMMENTS_BEHIND_EXPRESSIONS: &str = "f(a  .b /* prettier-ignore */);
f(a  .b /* prettier-ignore */, c);
f(c, a  .b /* prettier-ignore */);
c[a  .b /* prettier-ignore */];
c?.[a  .b /* prettier-ignore */];
c[a  .b /* prettier-ignore */] = d;
import(a  .b /* prettier-ignore */);
!(a  .b /* prettier-ignore */);
typeof (a  .b /* prettier-ignore */);
(a  .b /* prettier-ignore */).c;
(a  .b /* prettier-ignore */)();
[a  .b /* prettier-ignore */];
[a  .b /* prettier-ignore */, c];
[c, a  .b /* prettier-ignore */];
[...a  .b /* prettier-ignore */];
x = { a: a  .b /* prettier-ignore */ };
x = { a: a  .b /* prettier-ignore */, c };
x = { ...a  .b /* prettier-ignore */ };
x = { [a  .b /* prettier-ignore */]: c };
x = c ? a  .b /* prettier-ignore */ : d;
x = a  .b /* prettier-ignore */ ? c : d;
x = c ? d : a  .b /* prettier-ignore */;
x = c ? d : a  .b /* prettier-ignore */ ;f;
x = a  .b /* prettier-ignore */;
x = a  .b /* prettier-ignore */, c;
let x = a  .b /* prettier-ignore */;
let x = a  .b /* prettier-ignore */, c;
a  .b /* prettier-ignore */;
return_(a  .b /* prettier-ignore */);
function f() { return a  .b /* prettier-ignore */; }
function f() { throw a  .b /* prettier-ignore */; }
function f() { return a  .b /* prettier-ignore */ }
x = a  .b /* prettier-ignore */ + c;
x = c + a  .b /* prettier-ignore */;
x = a  .b /* prettier-ignore */ && c;
x = (c && a  .b /* prettier-ignore */) || d;
x = a  .b /* prettier-ignore */ .c;
x = a  .b /* prettier-ignore */ [c];
x = a  .b /* prettier-ignore */ (c);
x = a  .b /* prettier-ignore */ ?.c;
x = () => a  .b /* prettier-ignore */;
f(() => a  .b /* prettier-ignore */);
x = c => ({ d: a  .b /* prettier-ignore */ });
x = async () => await a  .b /* prettier-ignore */;
function* g() { yield a  .b /* prettier-ignore */; }
x = !a  .b /* prettier-ignore */;
x = `${a  .b /* prettier-ignore */}`;
switch (a  .b /* prettier-ignore */) {}
switch (c) { case a  .b /* prettier-ignore */: d; }
if (a  .b /* prettier-ignore */) c;
while (a  .b /* prettier-ignore */) c;
do c; while (a  .b /* prettier-ignore */);
for (a  .b /* prettier-ignore */;;) c;
for (;a  .b /* prettier-ignore */;) c;
for (;;a  .b /* prettier-ignore */) c;
for (c of a  .b /* prettier-ignore */) d;
for (c in a  .b /* prettier-ignore */) d;
for (a  .b /* prettier-ignore */ of c) d;
with (a  .b /* prettier-ignore */) c;
class A extends a  .b /* prettier-ignore */ {}
class A { b = a  .b /* prettier-ignore */; }
class A { b = a  .b /* prettier-ignore */ }
class A { [a  .b /* prettier-ignore */] = c }
class A { [a  .b /* prettier-ignore */]() {} }
export default a  .b /* prettier-ignore */;
function f(c = a  .b /* prettier-ignore */) {}
({ c = a  .b /* prettier-ignore */ } = d);
[c = a  .b /* prettier-ignore */] = d;
a  .b /* prettier-ignore */ = c;
a  .b /* prettier-ignore */ += c;
a  .b /* prettier-ignore */++;
new (a  .b /* prettier-ignore */)();
new c(a  .b /* prettier-ignore */);
f`${a  .b /* prettier-ignore */}`;
x = (a  .b /* prettier-ignore */, c);
x = a  .b /* prettier-ignore */ in c;
x = a  .b /* prettier-ignore */ instanceof c;
delete a  .b /* prettier-ignore */;
void a  .b /* prettier-ignore */;
a  .b /* prettier-ignore */ ? c : d;
<a b={a  .b /* prettier-ignore */} />;
<a>{a  .b /* prettier-ignore */}</a>;
<a {...a  .b /* prettier-ignore */} />;
<a>{...a  .b /* prettier-ignore */}</a>;
if (c) a  .b /* prettier-ignore */; else d;
if (c) a  .b /* prettier-ignore */;
{ a  .b /* prettier-ignore */ }
{ a  .b /* prettier-ignore */; }
f(a  .b /* prettier-ignore */, () => { c; });
f(function () { c; }, a  .b /* prettier-ignore */);
function f(a  = b /* prettier-ignore */) {}
function f(a  = b /* prettier-ignore */, c) {}
function f(c, a  = b /* prettier-ignore */) {}
(a  = b /* prettier-ignore */) => c;
let { a  : b /* prettier-ignore */ } = c;
let { a  : b /* prettier-ignore */, d } = c;
let [a  = b /* prettier-ignore */] = c;
x = { a  : b /* prettier-ignore */ };
x = { a  : b /* prettier-ignore */, c };
x = { a( ) {} /* prettier-ignore */ };
import { a  as b /* prettier-ignore */ } from \"c\";
import { a  as b /* prettier-ignore */, c } from \"c\";
export { a  as b /* prettier-ignore */, c };
class A { a( ) {} /* prettier-ignore */ }
class A { a  = b; /* prettier-ignore */ }
class A { a  = b; /* prettier-ignore */
c; }
{ a  .b; /* prettier-ignore */ }
a  .b; /* prettier-ignore */ c;
a  .b; /* prettier-ignore */;
try { a  .b } /* prettier-ignore */ catch {}
try { a  .b } /* prettier-ignore */ finally {}
if (c) { a  .b } /* prettier-ignore */ else d;
if (c) { a  .b } /* prettier-ignore */;
do { a  .b } /* prettier-ignore */ while (c);
switch (c) { case   1: d /* prettier-ignore */ }
import   a /* prettier-ignore */ from \"c\";
x = function ( ) {} /* prettier-ignore */;
f(function ( ) {} /* prettier-ignore */);
f(( ) => {
 d; } /* prettier-ignore */);
c[`b
c` /* prettier-ignore */];
<a b={(c) => {
  d;
} /* prettier-ignore */} />;
class A { a  = b } /* prettier-ignore */;
function f() { a  .b } /* prettier-ignore */;
x = () => { a  .b } /* prettier-ignore */;
if (a( // c1
) /* prettier-ignore */  /* c3 */
) b;
if (a(
) /* prettier-ignore */
) b;
if (a  .b /* prettier-ignore */
) b;
if (a(// c1
) /* c3 */
) b;
if (a  .b(b,
c) /* prettier-ignore */ ) b;
while (a  .b(b,
c) /* prettier-ignore */ ) b;
if ((a,   b) /* prettier-ignore */) c;
if ((a,   b /* prettier-ignore */)) c;
if (/** @type {T} */ (a  .b) /* prettier-ignore */) c;
if (!(a   ||  b) /* prettier-ignore */) c;
do {} while (a  .b /* prettier-ignore */);
switch (a  .b /* prettier-ignore */) {}
for (const a of b  .c /* prettier-ignore */) {}
for (;a  .b /* prettier-ignore */;) {}
if (a  .b
// prettier-ignore
) c;
class A { m(a) /** @type {T} */ {} }
class A { m(a) /* prettier-ignore */ {} }
x = { m(a) /* prettier-ignore */ {} }
class A { m(a) /** @type {T} */ { b } }
function m(a) /** @type {T} */ { b }
class A { m(a) /* prettier-ignore */ { b  .c } }
class A { m(a) // prettier-ignore
{ b  .c } }
";

const IGNORE_COMMENTS_BEHIND_TYPES: &str = "type A = B  <C> /* prettier-ignore */;
type A = B  <C> /* prettier-ignore */ | D;
type A = D | B  <C> /* prettier-ignore */;
type A = B  <C> /* prettier-ignore */ & D;
type A = [B  <C> /* prettier-ignore */];
type A = [B  <C> /* prettier-ignore */, D];
type A = [D, B  <C> /* prettier-ignore */];
type A = (B  <C> /* prettier-ignore */);
type A = (B  <C> /* prettier-ignore */)[];
type A = B  <C> /* prettier-ignore */ [];
type A = D[B  <C> /* prettier-ignore */];
type A = D<B  <C> /* prettier-ignore */>;
type A = D<B  <C> /* prettier-ignore */, E>;
type A = D<E, B  <C> /* prettier-ignore */>;
let a: B  <C> /* prettier-ignore */;
let a: B  <C> /* prettier-ignore */ = d;
function f(a: B  <C> /* prettier-ignore */) {}
function f(a: B  <C> /* prettier-ignore */, d) {}
function f(): B  <C> /* prettier-ignore */ {}
type A = { a: B  <C> /* prettier-ignore */ };
type A = { a: B  <C> /* prettier-ignore */; b };
interface A { a: B  <C> /* prettier-ignore */ }
interface A { a: B  <C> /* prettier-ignore */; b: c }
interface A { a:  B /* prettier-ignore */ }
type A = { a:  B /* prettier-ignore */ }
x = c as B  <C> /* prettier-ignore */;
x = (c as B  <C> /* prettier-ignore */).d;
x = c satisfies B  <C> /* prettier-ignore */;
x = <B  <C> /* prettier-ignore */>c;
x = a  .b /* prettier-ignore */ as c;
x = a  .b /* prettier-ignore */!;
type A = B  <C> /* prettier-ignore */ extends D ? E : F;
type A = D extends B  <C> /* prettier-ignore */ ? E : F;
type A = D extends E ? B  <C> /* prettier-ignore */ : F;
type A = D extends E ? F : B  <C> /* prettier-ignore */;
type A = keyof B  <C> /* prettier-ignore */;
type A = (a: B  <C> /* prettier-ignore */) => D;
type A = (a: D) => B  <C> /* prettier-ignore */;
type A<B  = C /* prettier-ignore */> = D;
type A<B = B  <C> /* prettier-ignore */> = D;
enum A { a  = 1 /* prettier-ignore */ }
enum A { a  = 1 /* prettier-ignore */, b }
enum A { a = b  .c /* prettier-ignore */ }
enum A { a = b  .c /* prettier-ignore */, b }
class A extends B<B  <C> /* prettier-ignore */> {}
class A implements B  <C> /* prettier-ignore */ {}
class A implements B  <C> /* prettier-ignore */, D {}
class A { a: B  <C> /* prettier-ignore */; }
class A { a: B  <C> /* prettier-ignore */ = d; }
type A = `${B  <C> /* prettier-ignore */}`;
f<B  <C> /* prettier-ignore */>();
abstract class A { abstract  a( ); /* prettier-ignore */ }
namespace A { a  .b; /* prettier-ignore */ }
type A = { [a: B  <C> /* prettier-ignore */]: b };
type A = { [a in B  <C> /* prettier-ignore */]: b };
type A = { [a in b]: B  <C> /* prettier-ignore */ };
";

const IGNORE_COMMENTS_BELOW_EXPRESSIONS: &str = "f(a  .b // prettier-ignore
);
f(c, a  .b // prettier-ignore
);
c?.[a  .b // prettier-ignore
];
import(a  .b // prettier-ignore
);
typeof (a  .b // prettier-ignore
);
(a  .b // prettier-ignore
)();
[a  .b // prettier-ignore
, c];
[...a  .b // prettier-ignore
];
x = { a: a  .b // prettier-ignore
, c };
x = a  .b // prettier-ignore
 ? c : d;
x = c ? d : a  .b // prettier-ignore
 ;f;
x = a  .b // prettier-ignore
, c;
let x = a  .b // prettier-ignore
, c;
return_(a  .b // prettier-ignore
);
function f() { throw a  .b // prettier-ignore
; }
x = a  .b // prettier-ignore
 .c;
x = a  .b // prettier-ignore
 (c);
x = () => a  .b // prettier-ignore
;
x = c => ({ d: a  .b // prettier-ignore
 });
function* g() { yield a  .b // prettier-ignore
; }
x = `${a  .b // prettier-ignore
}`;
switch (c) { case a  .b // prettier-ignore
: d; }
while (a  .b // prettier-ignore
) c;
for (;;a  .b // prettier-ignore
) c;
with (a  .b // prettier-ignore
) c;
class A { b = a  .b // prettier-ignore
; }
export default a  .b // prettier-ignore
;
({ c = a  .b // prettier-ignore
 } = d);
a  .b // prettier-ignore
 = c;
new c(a  .b // prettier-ignore
);
x = (a  .b // prettier-ignore
, c);
delete a  .b // prettier-ignore
;
a  .b // prettier-ignore
 ? c : d;
<a>{a  .b // prettier-ignore
}</a>;
<a>{...a  .b // prettier-ignore
}</a>;
if (c) a  .b // prettier-ignore
;
{ a  .b // prettier-ignore
; }
f(function () { c; }, a  .b // prettier-ignore
);
function f(a  = b // prettier-ignore
, c) {}
(a  = b // prettier-ignore
) => c;
let { a  : b // prettier-ignore
, d } = c;
x = { a  : b // prettier-ignore
 };
x = { a( ) {} // prettier-ignore
 };
import { a  as b // prettier-ignore
, c } from \"c\";
class A { a  = b; // prettier-ignore
 }
{ a  .b; // prettier-ignore
 }
a  .b; // prettier-ignore
if (c) { a  .b } // prettier-ignore
switch (c) { case   1: d // prettier-ignore
 }
x = function ( ) {} // prettier-ignore
;
f(( ) => {
 d; } // prettier-ignore
);
<a b={(c) => {
  d;
} // prettier-ignore
} />;
function f() { a  .b } // prettier-ignore
f(a  .b
// prettier-ignore
, c);
c[a  .b
// prettier-ignore
];
c[a  .b
// prettier-ignore
] = d;
!(a  .b
// prettier-ignore
);
[a  .b
// prettier-ignore
];
[c, a  .b
// prettier-ignore
];
x = { a: a  .b
// prettier-ignore
 };
x = { ...a  .b
// prettier-ignore
 };
x = c ? a  .b
// prettier-ignore
 : d;
x = c ? d : a  .b
// prettier-ignore
;
x = a  .b
// prettier-ignore
;
let x = a  .b
// prettier-ignore
;
a  .b
// prettier-ignore
;
function f() { return a  .b
// prettier-ignore
; }
function f() { return a  .b
// prettier-ignore
 }
x = c + a  .b
// prettier-ignore
;
x = (c && a  .b
// prettier-ignore
) || d;
f(() => a  .b
// prettier-ignore
);
x = async () => await a  .b
// prettier-ignore
;
x = !a  .b
// prettier-ignore
;
switch (a  .b
// prettier-ignore
) {}
if (a  .b
// prettier-ignore
) c;
do c; while (a  .b
// prettier-ignore
);
for (c of a  .b
// prettier-ignore
) d;
for (a  .b
// prettier-ignore
 of c) d;
class A { b = a  .b
// prettier-ignore
 }
function f(c = a  .b
// prettier-ignore
) {}
[c = a  .b
// prettier-ignore
] = d;
a  .b
// prettier-ignore
 += c;
new (a  .b
// prettier-ignore
)();
f`${a  .b
// prettier-ignore
}`;
x = a  .b
// prettier-ignore
 instanceof c;
<a b={a  .b
// prettier-ignore
} />;
<a {...a  .b
// prettier-ignore
} />;
if (c) a  .b
// prettier-ignore
; else d;
{ a  .b
// prettier-ignore
 }
f(a  .b
// prettier-ignore
, () => { c; });
function f(a  = b
// prettier-ignore
) {}
function f(c, a  = b
// prettier-ignore
) {}
let { a  : b
// prettier-ignore
 } = c;
let [a  = b
// prettier-ignore
] = c;
x = { a  : b
// prettier-ignore
, c };
import { a  as b
// prettier-ignore
 } from \"c\";
export { a  as b
// prettier-ignore
 };
class A { a( ) {}
// prettier-ignore
 }
class A { a  = b;
// prettier-ignore

c; }
a  .b;
// prettier-ignore
 c;
if (c) { a  .b }
// prettier-ignore
 else d;
do { a  .b }
// prettier-ignore
 while (c);
f(function ( ) {}
// prettier-ignore
);
c[`b
c`
// prettier-ignore
];
class A { a  = b }
// prettier-ignore
x = () => { a  .b }
// prettier-ignore
;
";

const IGNORE_COMMENTS_BELOW_TYPES: &str = "type A = B  <C> // prettier-ignore
;
type A = D | B  <C> // prettier-ignore
;
type A = [B  <C> // prettier-ignore
];
type A = [D, B  <C> // prettier-ignore
];
type A = (B  <C> // prettier-ignore
)[];
type A = D[B  <C> // prettier-ignore
];
type A = D<B  <C> // prettier-ignore
, E>;
let a: B  <C> // prettier-ignore
;
function f(a: B  <C> // prettier-ignore
) {}
type A = { a: B  <C> // prettier-ignore
; b };
interface A { a: B  <C> // prettier-ignore
; b: c }
x = c as B  <C> // prettier-ignore
;
x = c satisfies B  <C> // prettier-ignore
;
type A = D extends E ? B  <C> // prettier-ignore
 : F;
type A = keyof B  <C> // prettier-ignore
;
type A = (a: D) => B  <C> // prettier-ignore
;
type A<B = B  <C> // prettier-ignore
> = D;
enum A { a  = 1 // prettier-ignore
, b }
enum A { a = b  .c // prettier-ignore
, b }
class A { a: B  <C> // prettier-ignore
; }
@a  .b // prettier-ignore
 class A {}
f<B  <C> // prettier-ignore
>();
namespace A { a  .b; // prettier-ignore
 }
type A = { [a in B  <C> // prettier-ignore
]: b };
type A = B  <C>
// prettier-ignore
 | D;
type A = B  <C>
// prettier-ignore
 & D;
type A = [B  <C>
// prettier-ignore
, D];
type A = B  <C>
// prettier-ignore
 [];
type A = D<B  <C>
// prettier-ignore
>;
type A = D<E, B  <C>
// prettier-ignore
>;
let a: B  <C>
// prettier-ignore
 = d;
function f(a: B  <C>
// prettier-ignore
, d) {}
type A = { a: B  <C>
// prettier-ignore
 };
interface A { a: B  <C>
// prettier-ignore
 }
interface A { a:  B
// prettier-ignore
 }
type A = { a:  B
// prettier-ignore
 }
type A = D extends B  <C>
// prettier-ignore
 ? E : F;
type A = (a: B  <C>
// prettier-ignore
) => D;
type A<B  = C
// prettier-ignore
> = D;
enum A { a  = 1
// prettier-ignore
 }
enum A { a = b  .c
// prettier-ignore
 }
class A extends B<B  <C>
// prettier-ignore
> {}
class A implements B  <C>
// prettier-ignore
, D {}
class A { a: B  <C>
// prettier-ignore
 = d; }
abstract class A { abstract  a( );
// prettier-ignore
 }
";

const IGNORE_COMMENTS_ABOVE_UNIONS: &str = "type A =
 // prettier-ignore
 | B  <D>
  | C  <D>
;
type A =
/* prettier-ignore */ | B  <D>
  | C  <D>
;
type A =
/* prettier-ignore */ B  <D>
  | C  <D>
;
type A =
/* prettier-ignore */
B  <D>
  | C  <D>
;
type A = |
// prettier-ignore
B  <D>
  | C  <D>
;
type A = | // prettier-ignore
B  <D>
  | C  <D>
;
type A =
 // c
 // prettier-ignore
 | B  <D>
  | C  <D>
;
type A =
 // prettier-ignore
 // c
 | B  <D>
  | C  <D>
;
let a:
 // prettier-ignore
 | B  <D>
  | C  <D>
;
function f(a:
 // prettier-ignore
 | B  <D>
  | C  <D>
) {}
interface A { a:
 // prettier-ignore
 | B  <D>
  | C  <D>
}
type A = F<
 // prettier-ignore
 | B  <D>
  | C  <D>
>;
type A = [
 // prettier-ignore
 | B  <D>
  | C  <D>
];
type A = (
 // prettier-ignore
 | B  <D>
  | C  <D>
)[];
type A = X &
 // prettier-ignore
 (| B  <D>
  | C  <D>)
;
type A = X extends Y ?
 // prettier-ignore
 | B  <D>
  | C  <D> :
 // prettier-ignore
 | B  <D>
  | C  <D>\x20
;
type A =
 // prettier-ignore
 | B  <D>
;
type A =
 // prettier-ignore
 | { a:  b }
 | null
;
x = a as
 // prettier-ignore
 | B  <D>
  | C  <D>
;
type A =
 // prettier-ignore
 | Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb  <D>
  | Ccccccccccccccccccccccccccccccccc  <D> | Ddddddddddddddddddddddddddddddddddd  <D>
;
export type A =
 // prettier-ignore
 | B  <D>
  | C  <D>
;
type A =
 // prettier-ignore
 | (B  | D)
  | C  <D>
;
type A = () =>
 // prettier-ignore
 | B  <D>
  | C  <D>
;
type A =
 // prettier-ignore
 | B  <D>
  | C  <D> extends X ? 1 : 2;
type A = { [a in
 // prettier-ignore
 | \"b\" \x20
  | C  <D>]: e };
type A =
 // prettier-ignore
 | (B  <D>)[]
  | C  <D>
;
type A =
 | B  <D>
 // prettier-ignore
  | C  <D>
  | E  <D>
;
type A =
 // prettier-ignore
 | B  <D> // c
  | C  <D> // d
  | E  <D>
;
type A =
 // prettier-ignore
 | \"a\"
 /* b */
  | \"b\"
;
type A<B =
 // prettier-ignore
 | C  <D>
  | E  <D>> = F;
type A = keyof (
 // prettier-ignore
 | C  <D>
  | E  <D>);
function f():
 // prettier-ignore
 | C  <D>
  | E  <D> {}
class A { a:
 // prettier-ignore
 | C  <D>
  | E  <D> = b; }
";

const IGNORE_COMMENTS_BEFORE_SEMICOLONS: &str = "type   A = B  <C> // prettier-ignore
;
type   A = B  <C>; // prettier-ignore
type   A = B  <C> // prettier-ignore
export   type   A = B  <C> // prettier-ignore
;
let   a = b  .c // prettier-ignore
;
let   a = b  .c /* prettier-ignore */;
type   A = B  <C> /* prettier-ignore */;
type   A = B  <C> /* prettier-ignore */ /* c */;
type   A = B  <C> /* c */ /* prettier-ignore */; // d
import   A =   B.C /* prettier-ignore */;
declare   let a :  b  /* prettier-ignore */;
export   =   b  .c /* prettier-ignore */;
export   default   b  .c /* prettier-ignore */;
export   *   from \"a\" /* prettier-ignore */;
declare   function f(  ): b  .c /* prettier-ignore */;
abstract class A { m(  ): b  .c /* prettier-ignore */; }
return_:   b  .c /* prettier-ignore */;
declare   function f(  ): b  .c // prettier-ignore
;
export   =   b  .c // prettier-ignore
;
import   A =   B.C // prettier-ignore
;
import   A =   require( \"a\" ) /* prettier-ignore */;
export   as   namespace   A /* prettier-ignore */;
declare   module   \"a\" /* prettier-ignore */;
type   A =
  | B
  | C  <D> /* prettier-ignore */;
type   A =
  | B
  | C  <D> // prettier-ignore
;
export   type   A = B  <C> /* prettier-ignore */;
export declare   function f(  ): b  .c /* prettier-ignore */;
type   A = {
a:  b } /* prettier-ignore */;
type A =
  | B
  | C  <D> // prettier-ignore
;
type A = | B
  | C  <D> // prettier-ignore
;
type A = B
  | C  <D> // prettier-ignore
;
type A = B
  | C  <D> /* prettier-ignore */
;
type A = B | C  <D> // prettier-ignore
;
type A = {
  a:  b } // prettier-ignore
;
type A =
 // prettier-ignore
 | B
  | C  <D>
;
type A = Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb | Ccccccccccccccccccccccccccccccccccccccccccccc  <D> /* prettier-ignore */
;
type A = Bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb | null /* prettier-ignore */
;
type A = null | { a:  b
} // prettier-ignore
;
export type A = B | C  <D> // prettier-ignore
;
type A = B  <C>; // prettier-ignore
(a)();
(a, b)();
type A = B  <C> // prettier-ignore
;(a, b)();
type A = (keyof  B // prettier-ignore
)[];
(a, b)();
type A = B<C> // c
;(a, b)();
type A = (keyof  B // c
)[];
(a, b)();
let a = b  .c; // prettier-ignore
(a, b)();
export type A = (keyof  B // prettier-ignore
)[];
(a, b)();
type A = B  <C>;
(a, b)();
";

const COMMENTS_BEHIND_JSX_IN_CONDITIONALS: &str = "x = a ? <a /> /* c */ : c;
x = a ? <a /> /* prettier-ignore */ : c;
x = a ? b /* c */ : <c />;
x = a ? <a b   = \"1\" /> /* prettier-ignore */ : c;
x = a ? (<a />) /* c */ : c;
x = a ? <a /> // c
 : c;
x = a ? <a /> /* c */ : c;
x = a ? <a /> // c
 : c;
x = a ? <a /> /* c */ : <b />;
x = a ? (<a><b /><c /></a> /* c */) : <bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb />;
x = a ? b : /** @type {T} */
 e;
x = a ? /** @type {T} */ (<b />) : /** @type {T} */
 e;
x = a ? b : /** @type {T} */
 (e);
";

const IGNORED_JSX_BEHIND_KEYWORDS: &str =
    "function f() { return /* prettier-ignore */ <a   b = \"1\"/>; }
function f() { return /* prettier-ignore */ <a
 b = \"1\"/>; }
function* f() { yield /* prettier-ignore */ <a   b = \"1\"/>; }
function f() { throw /* prettier-ignore */ <a   b = \"1\"/>; }
function f() { return /* c */ <a   b = \"1\"/>; }
function f() { return ( // prettier-ignore
<a   b = \"1\"/>); }
";

const IGNORE_COMMENTS_IN_FRONT_OF_BLOCKS: &str = "if (a) /* prettier-ignore */ { b  .c }
if (a) /* prettier-ignore */ { b  .c } else { d  .e }
while (a) /* prettier-ignore */ { b  .c } /* z */;
for (;;) /* prettier-ignore */ { b  .c } // z
if (a) /* prettier-ignore */ { b  .c /* y */ } // z
else c;
if (a) // prettier-ignore
{ b  .c }
if (a)
// prettier-ignore
{ b  .c }
while (a) // prettier-ignore
{ b  .c }
while (a)
// prettier-ignore
{ b  .c }
for (;;) // prettier-ignore
{ b  .c }
for (a of b) // prettier-ignore
{ b  .c }
if (a) b; else // prettier-ignore
{ b  .c }
if (a) b; else /* prettier-ignore */ { b  .c }
with (a) // prettier-ignore
{ b  .c }
";

const IGNORE_COMMENTS_AROUND_AS: &str = "x = a /* c */ as B;
x = a /* c */ satisfies B;
x = (a + b) /* c */ as B;
x = a as /* c */ B;
(a + b) /* c */ (d);
a.b /* c */ (d);
new (a + b) /* c */ (d);
new a /* c */ (d);
x = a  .b /* prettier-ignore */ as c;
x = a  .b /* c */ as /* prettier-ignore */ B  <C>;
x = a  .b /* c */ satisfies /* prettier-ignore */ B  <C>;
";

const LINE_COMMENTS_BEHIND_TYPE_NAMES: &str = "type K // c
  = L   |   M;
type K // c
  = A<B> extends C ? D : E;
type K // c
  = /* d */ L   |   M;
type K<T> // c
  = L   |   M;
type K
// c
  = L   |   M;
export type K // c
  = L   |   M;
type K // c
  = { a: b };
type K // c
  = L   |   M;
let k // prettier-ignore
  = L  .M;
k // prettier-ignore
  = L  .M;
type K /* prettier-ignore */ = L  <M>;
type K /* prettier-ignore */ = L  | M;
type K /* c */ = L  | M;
let k /* prettier-ignore */ = L  .M;
k /* prettier-ignore */ = L  .M;
class A { k // prettier-ignore
  = L  .M; }
class A { k /* prettier-ignore */ = L  .M; }
type K // prettier-ignore
  = | L   |   M;
type K // prettier-ignore
  = L   |   M;
let k: // prettier-ignore
   L   |   M;
type K<T> // prettier-ignore
  = L   |   M;
type K
// prettier-ignore
  = L   |   M;
type K
// prettier-ignore
  = L  <A>;
type K = (B // b
 | C  <D> /* prettier-ignore */)[];
type K = (B
 | C  <D> /* prettier-ignore */)[];
type K = (B  <D> // prettier-ignore
 | C  <D>)[];
type K = B  <D> // prettier-ignore
 | C  <D>;
";

const IGNORE_COMMENTS_IN_PARENTHESES: &str = "x = (a, c  .d /* prettier-ignore */ );
let x = (a, c  .d /* prettier-ignore */ );
f((a, c  .d /* prettier-ignore */ ));
f((a, c  .d /* c */ ));
x = [(a, c  .d /* prettier-ignore */ )];
x = { a: (a, c  .d /* prettier-ignore */ ) };
(a, c  .d /* prettier-ignore */ ).b;
(a, c  .d /* prettier-ignore */ );
(a, c  .d /* c */ );
x = (a = c  .d /* c */);
() => (a = c  .d /* prettier-ignore */);
f(a = c  .d /* prettier-ignore */);
if (a = c  .d /* prettier-ignore */) b;
(a  .b /* prettier-ignore */);
(a  .b /* prettier-ignore */ );
(a = c  .d /* prettier-ignore */ );
(a = c  .d /* c */ );
x = a /** @type {T} */ ? b : c;
x = a ? b /* c */ /** @type {T} */ : c;
";

const IGNORED_ARROW_BODIES: &str = "f((a) =>
// prettier-ignore
 { b; }, c);
f((a) => // prettier-ignore
 { b; }, c);
f((a) => /* prettier-ignore */ { b; }, c);
x = () =>
// prettier-ignore
 { b  .c; };
";

const COMMENTS_BEHIND_IGNORED_STATEMENTS: &str = "if (a) b; else { c; /* c2 */
// prettier-ignore
 }
{ c  .d /* c2 */
// prettier-ignore
 }
{ c  .d; /* c2 */
// prettier-ignore
 }
{ c  .d; // c2
// prettier-ignore
 }
{ c  .d /* c2 */
// e
 }
function f() { let a = c  .d /* c2 */
// prettier-ignore
 }
function f() { return c  .d /* c2 */
// prettier-ignore
 }
if (a) { c  .d /* c2 */
// prettier-ignore
 } else { b; }
";

const IGNORED_TYPE_CASTS: &str = "new (/** @type {T} */ (a /* prettier-ignore */ ))();
/** @type {T} */ (a /* prettier-ignore */ )();
x = f(/** @type {T} */ (a) /* prettier-ignore */ );
";

const TYPE_COMMENTS_IN_CONDITIONALS: &str = "x = a ? (<a />) /** @type {T} */  : (<b />);
x = a ? (<a />) /** @type {T} */  : c;
x = a ? b /** @type {T} */  : c;
x = a ? b /** @type {T} */  : (c);
x = a /** @type {T} */ ? b : c;
x = a ? b /* c */ /** @type {T} */ : c;
";

const IGNORE_COMMENTS_BEHIND_SIGNATURES: &str = "class A { a?(b): C
// prettier-ignore
; a(b?) {} }
class A { a?(b): C  .D // prettier-ignore
; a(b?) {} }
class A { a(b): C  .D /* prettier-ignore */; a(b?) {} }
class A { a(b): C  .D; // prettier-ignore
 a(b?) {} }
abstract class A { abstract a(b): C  .D
// prettier-ignore
 }
class A { a? ( b ): C  .D // prettier-ignore
; a( b?) {} }
class A { a? ( b ): C  .D /* prettier-ignore */; a( b?) {} }
class A { a?  :  C  .D
// prettier-ignore
; a( b?) {} }
class A { a?  :  C  .D // prettier-ignore
; a( b?) {} }
class A { a?  =  c  .D // prettier-ignore
; a( b?) {} }
class A { [ a : B ]:  C  .D // prettier-ignore
; a( b?) {} }
class A { a( b?) { c  .d }
// prettier-ignore
}
class A { a( b?) { c  .d } // prettier-ignore
}
class A { a( b?) { c  .d } // prettier-ignore
b( ) {} }
class A { a( b?) { c  .d } /* prettier-ignore */ b( ) {} }
";

const IGNORED_BODIES_OF_ARROWS_WITHOUT_PARAMETERS: &str = "x = () => // prettier-ignore
{ a  .b; c  .d };
f(() => // prettier-ignore
{ a  .b; c  .d });
f(() => // prettier-ignore
{ a  .b; c  .d }, []);
x = () => // c
// prettier-ignore
{ a  .b; c  .d };
x = (a) => // prettier-ignore
{ a  .b; c  .d };
x = a => // prettier-ignore
{ a  .b; c  .d };
x = (a) =>
// prettier-ignore
{ a  .b; c  .d };
x = (a) =>
// c
// prettier-ignore
{ a  .b; c  .d };
x = () => // prettier-ignore
a  .b;
x = (a) => // prettier-ignore
a  .b;
x = (...a) => // prettier-ignore
{ a  .b; c  .d };
x = (a) => /* c */ // prettier-ignore
{ a  .b; c  .d };
x = () => // c
{ a  .b; c  .d };
x = (/* a */) => // prettier-ignore
{ a  .b; c  .d };
";

const IGNORE_COMMENTS_BEHIND_LAST_PARTS: &str = "x = (a  .b, c  .d /* prettier-ignore */);
let x = (a   =   c  .d /* prettier-ignore */);
const x = (a  ,  b /* prettier-ignore */);
x = () => (a  .b, c  .d /* prettier-ignore */);
function f() { return (a  .b, c  .d /* prettier-ignore */); }
f((a  .b, c  .d /* prettier-ignore */));
(a  .b, c  .d /* prettier-ignore */);
x = (a  .b, c  .d // prettier-ignore
);
x = () => (a  .b, c  .d // prettier-ignore
);
function f() { return (a  .b, c  .d // prettier-ignore
); }
x = (a  .b  =   c  .d /* prettier-ignore */);
() => (a  .b  =   c  .d /* prettier-ignore */);
function f() { return (a  .b  =   c  .d /* prettier-ignore */); }
x = (a  .b, c  .d) /* prettier-ignore */;
x = [(a  .b, c  .d /* prettier-ignore */)];
let x = (a  .b, c  .d, (e  .f /* prettier-ignore */));
(a  .b  =   c  .d /* prettier-ignore */);
x = (a  .b, c  .d /* prettier-ignore */ /* d */);
x = (a  .b, c  .d /* prettier-ignore */ + e);
(a  .b, c  .d // prettier-ignore
);
({ a: (a  .b, c  .d /* prettier-ignore */) });
x = (a  .b  =   c  .d /* prettier-ignore */);
x = y = (a  .b  =   c  .d /* prettier-ignore */);
x = () => (a  .b  =   c  .d /* prettier-ignore */);
let x = y = (a  .b  =   c  .d /* prettier-ignore */);
x = (y = (a  .b  =   c  .d /* prettier-ignore */));
";

const IGNORE_COMMENTS_BEHIND_OPERATORS: &str = "x = (a  => b // prettier-ignore
) ?? c;
x = (a  ,b // prettier-ignore
) + c;
x = (a  ? b : d // prettier-ignore
) + c;
x = (a  && b // prettier-ignore
) || c;
x = a  .b // prettier-ignore
+ c;
if (a  .b && // prettier-ignore
 c  .d) e;
x = a  .b + // prettier-ignore
 c  .d;
x = a  .b + c  .d + // prettier-ignore
 e  .f;
x = a  .b +
// prettier-ignore
 c  .d;
x = a  .b
// prettier-ignore
 + c  .d;
x = a  .b && c  .d && // prettier-ignore
 e  .f && g  .h;
type A = B  .C /* prettier-ignore */ | D;
type A = B  .C | // prettier-ignore
 D  .E;
";

const IGNORE_COMMENTS_IN_FRONT_OF_OPERATORS: &str = "x = a  .b + /* prettier-ignore */ c  .d;
x = a  .b /* prettier-ignore */ `x`;
x = a  .b /* prettier-ignore */ < c;
x = a  .b /* prettier-ignore */ <= c;
x = a  .b /* prettier-ignore */ << c;
x = a  .b /* prettier-ignore */ > c;
for (i = 0; i  .a /* prettier-ignore */ < c; i++) d;
x = a  .b /* prettier-ignore */ instanceof c;
x = a  .b /* prettier-ignore */ + c;
x = a  .b /* prettier-ignore */ ? c : d;
class A extends a  .b /* prettier-ignore */ implements C {}
";

const IGNORE_COMMENTS_IN_FRONT_OF_MORE_BLOCKS: &str =
    "do /* prettier-ignore */ { b  .c } while (a);
try /* prettier-ignore */ { b  .c } catch { d }
try { b  .c } catch /* prettier-ignore */ { d  .e }
try { b  .c } catch (e) /* prettier-ignore */ { d  .e }
try { b  .c } finally /* prettier-ignore */ { d  .e }
a: /* prettier-ignore */ { d  .e }
do // prettier-ignore
{ b  .c } while (a);
try // prettier-ignore
{ b  .c } catch { d }
try
// prettier-ignore
{ b  .c } catch { d }
try { b  .c } finally // prettier-ignore
{ d  .e }
try { b  .c } finally
// prettier-ignore
{ d  .e }
a:
// prettier-ignore
{ d  .e }
";

const IGNORE_COMMENTS_BEHIND_DECORATORS: &str = "@a( )
// prettier-ignore
class A {}
@a( ) // prettier-ignore
class A {}
@a( ) /* prettier-ignore */ @b( ) class A {}
@a( ) @b( ) /* prettier-ignore */ class A {}
class A { @a( ) /* prettier-ignore */ b  = 1 }
class A { @a( )
// prettier-ignore
 b  = 1 }
class A { @a( ) // prettier-ignore
 b  = 1 }
class A { @a( ) /* prettier-ignore */ b( ) {} }
@a( ) /* prettier-ignore */ export class A {}
export @a( ) /* prettier-ignore */ class A {}
class A { constructor(@a( ) /* prettier-ignore */ b  : c) {} }
@a( ) /* prettier-ignore */ abstract class A {}
switch (a  .b) /* prettier-ignore */ { case c: }
switch (a  .b) // prettier-ignore
{}
import { a  as b } /* prettier-ignore */ from \"d\";
export { a  as b } /* prettier-ignore */ from \"d\";
";

const COMMENTS_IN_UNIONS_OF_REST_ELEMENTS: &str = "type A = [...(B  | C // c
)];
type A = [...(B  | C /* c */)];
type A = [d: E, ...(B  | C // c
)];
";

const COMMENTS_BEHIND_IGNORED_MEMBERS: &str = "class A { a = 1 // c
// prettier-ignore
}
b  .c;
class A { a = 1 // c
// prettier-ignore
// d
}
b  .c;
class A { a = 1 /* c */
// prettier-ignore
}
b  .c;
class A { a = 1; // c
// prettier-ignore
}
b  .c;
function f() { \"use strict\" // c2
// prettier-ignore
}
function f() { \"use strict\"; // c2
// prettier-ignore
}
namespace A { \"a  b\" // c2
// prettier-ignore
}
\"use strict\" // c2
// prettier-ignore
class A { a = 1 // c
// d
}
b  .c;
class A { a: b  // c
// prettier-ignore
}
class A { a( ): b  // c
// prettier-ignore
}
b;
";

const IGNORED_NESTED_TYPE_CASTS: &str =
    "x = /** @type {T} */ (/* prettier-ignore */ /** @type {U} */ (a  .b));
x = /** @type {T} */ (/** @type {U} */ (a  .b) /* prettier-ignore */);
x = /** @type {T} */ (
// prettier-ignore
/** @type {U} */ (a  .b));
export default /** @type {T} */ (/* prettier-ignore */ /** @type {U} */ (a  .b));
x = /** @type {T} */ (/* prettier-ignore */ /** @type {U} */ (/** @type {V} */ (a  .b)));
x = /** @type {T} */ (/* prettier-ignore */ /** @type {U} */ (/** @type {V} */ (a  .b).c));
x = /** @type {T} */ (/** @type {U} */ (/** @type {V} */ (a  .b)) /* prettier-ignore */);
";

const COMMENTS_AROUND_EQUALS_SIGNS: &str = "type A // prettier-ignore
= { a:  B };
type A<B  = C> // prettier-ignore
= B  <C>;
type A
// prettier-ignore
= B  <C> | D;
const x // prettier-ignore
= { a:  b };
let x // prettier-ignore
= [a  .b];
x // prettier-ignore
+= [a  .b];
x /* prettier-ignore */
 = [a  .b];
x /* prettier-ignore */ = [a  .b];
x // prettier-ignore
= `a${ b  .c }`;
type A = // prettier-ignore
 B  .C;
type A = // prettier-ignore
 B  .C | D;
type A = // prettier-ignore
 { a:  B };
type A = // prettier-ignore
 B  <C>;
x = // prettier-ignore
 [a  .b];
x = // prettier-ignore
 `a${ b  .c}`;
x = // prettier-ignore
 a  ? b : c;
x = // prettier-ignore
 () =>  b;
x = // prettier-ignore
 function  () {};
x += // prettier-ignore
 a  .b;
class A { x = // prettier-ignore
 a  .b }
enum A { x = // prettier-ignore
 a  .b }
f(x = // prettier-ignore
 a  .b);
x = // prettier-ignore
 \"a\"  ;
x = // prettier-ignore
 a  || b;
x = /* prettier-ignore */
 a  .b;
({ a:  b, c } = // prettier-ignore
 d  .e);
let { a:  b, c } = // prettier-ignore
 d  .e;
let { a:  b, c } = // prettier-ignore
 { d:  e };
let a: B  <C> = // prettier-ignore
 { d:  e };
let a: B  <C> = // prettier-ignore
 d  .e;
x = y = // prettier-ignore
 d  .e;
x = // prettier-ignore
 // c
 d  .e;
x = // c
 // prettier-ignore
 d  .e;
x = // prettier-ignore
 class  {};
x = // prettier-ignore
 new   A();
x = // prettier-ignore
 a  `b`;
x = // prettier-ignore
 a  as B;
x = // prettier-ignore
 await   b;
for (x = // prettier-ignore
 a  .b;;);
import A = // prettier-ignore
 B  .C;
type A = // c
  // prettier-ignore
  | B  .D
  | C  .E;
type A = // c

  // prettier-ignore
  | B  .D
  | C  .E;
type A
  // prettier-ignore
  = B  .D
  | C  .E;
type A
  // c
  // prettier-ignore
  = B  .D
  | C  .E;
type A
  // prettier-ignore
  // c
  = B  .D
  | C  .E;
type A
  // prettier-ignore
  /* c */ = B  .D
  | C  .E;
type A // prettier-ignore
  = B  .D
  | C  .E;
type A =
  // prettier-ignore
  | B  .D
  | C  .E;
type A =
  // c
  // prettier-ignore
  | B  .D
  | C  .E;
type A = /* c */
  // prettier-ignore
  | B  .D
  | C  .E;
type A /* c */
= B  <C>;
type A /* c */
= B  <C> | D;
type A
// prettier-ignore
/* c */ = B  .D
  | C  .E;
type A /* c */
= B  extends C ? D : E;
type A /* c */
= { a:  B };
type Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa /* cccccccccccccccccccccccccccccccc */
= Baaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa<C>;
type Aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa /* cccccccccccccccccccccccccccccccc */
= Baaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa | C | Daaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa;
type A
/* c */
= B  <C>;
type A = /* c */
 B  <C>;
type A = /* c */
 B  <C> | D;
type A /* d */ = /* c */
 B  <C> | D;
type A<T> // prettier-ignore
= B  <C> | D;
type A<B  = C> // prettier-ignore
= B  extends C ? D : E;
type A // prettier-ignore
= B  <C> | D  <E>;
type A /* c */
// prettier-ignore
= B  <C> | D  <E>;
type A
/* prettier-ignore */ = B  <C> | D  <E>;
type A /* prettier-ignore */
= B  <C>;
type A /* prettier-ignore */
= B  <C> | D;
type A
// prettier-ignore
= B  <C>;
type A
// prettier-ignore
= B  <C> & D;
";

const IGNORE_COMMENTS_IN_CHAINS_OF_OPERATORS: &str = "x = d && f(  1) /* prettier-ignore */ && e;
x = d + f(  1) /* prettier-ignore */ + e;
x = f(  1) /* prettier-ignore */ + e;
x = d + f(  1) /* prettier-ignore */;
x = d + f(  1) /* prettier-ignore */ * e;
x = d || f(  1) /* prettier-ignore */ && e;
x = d && (f(  1) /* prettier-ignore */ && e);
x = d && f(  1) // prettier-ignore
 && e;
class A { #a; async m() { x = d && #a in b /* prettier-ignore */  && c; } }
x = a  + b /* prettier-ignore */ + c;
x = a  + b * (c  .d) /* prettier-ignore */ + e;
x = a  || b  .c /* prettier-ignore */ || d;
";

const IGNORED_TYPES_OF_MEMBERS: &str = "interface A { a:  B /* prettier-ignore */; c: D }
interface A { a:  B /* prettier-ignore */, c: D }
interface A { a:  B; /* prettier-ignore */ c: D }
interface A { a:  B // prettier-ignore
; c: D }
interface A { c: D; a:  B /* prettier-ignore */; }
interface A { a( ):  B /* prettier-ignore */; c: D }
type A = { a:  B /* prettier-ignore */; c: D };
interface A { a:  B  .C /* prettier-ignore */ }
interface A extends B  .C /* prettier-ignore */ { a  : 1 }
interface A /* prettier-ignore */ { a  : 1 }
interface A { a( ):  B  <C> /* prettier-ignore */; c: D }
interface A { a :  B  <C> /* prettier-ignore */; c: D }
interface A { a :  B  <C>; /* prettier-ignore */
 c: D }
interface A { a? /* prettier-ignore */; c: D }
interface A { [ a : B ]:  C  .D /* prettier-ignore */; c: D }
interface A { ( ):  C  .D /* prettier-ignore */; c: D }
interface A { new  ( ):  C  .D /* prettier-ignore */; c: D }
type A = { a:  B // prettier-ignore
 };
type A = { a:  B; // prettier-ignore
 };
type A = { a:  B  /* prettier-ignore */ };
type A = { a:  B
 // prettier-ignore
 };
type A = { a  ( ): B  <C> /* prettier-ignore */; c: D };
";

const IGNORED_LAST_MEMBERS_OF_UNIONS: &str = "type A = (B  <C> | D // prettier-ignore
)[];
type A = (B  <C> | D  <E> // prettier-ignore
)[];
type A = keyof (B  <C> | D  <E> // prettier-ignore
);
type A = (B  <C> // prettier-ignore
)[];
type A = (B  <C> & D  <E> // prettier-ignore
)[];
type A = (( ) => D  <E> // prettier-ignore
)[];
type A = [...(B  <C> | D  <E> // prettier-ignore
)];
type A = [(B  <C> | D  <E> // prettier-ignore
)?];
type A = [a: (B  <C> | D  <E> // prettier-ignore
)];
type A = [...a: (B  <C> | D  <E> // prettier-ignore
)];
";

const IGNORE_COMMENTS_IN_FRONT_OF_MEMBERS: &str = "class A extends (a  || b // prettier-ignore
) { d  = 1 }
class A extends B /* prettier-ignore */ { a  = 1 }
class A extends (B  || C) /* prettier-ignore */ { a  = 1 }
class A extends B // prettier-ignore
{ a  = 1 }
class A extends B  .C // prettier-ignore
{ a  = 1 }
class A extends B  .C
// prettier-ignore
{ a  = 1 }
class A /* prettier-ignore */ { a  = 1 }
class A // prettier-ignore
{ a  = 1 }
class A extends B<C  .D> /* prettier-ignore */ { a  = 1 }
interface A extends B  .C /* prettier-ignore */ { a  : 1 }
interface A /* prettier-ignore */ { a  : 1 }
class A { a(b  , c) /* prettier-ignore */ { c  .d } }
class A extends (a  || b /* prettier-ignore */) implements C  .D { d  = 1 }
class A extends (a  || b /* c */) { d  = 1 }
class A { a:  B /* prettier-ignore */; c:  D }
class A { a:  B  = c  .d /* prettier-ignore */; c:  D }
class A { abstract  a:  B // prettier-ignore
; c:  D }
enum A // prettier-ignore
{ a  = 1, b  = 2 }
enum A /* prettier-ignore */ { a  = 1, b  = 2 }
enum A
// prettier-ignore
{ a  = 1, b  = 2 }
enum A /* prettier-ignore */ { }
enum A /* c */ { a  = 1, b  = 2 }
namespace A // prettier-ignore
{ a  .b; c  .d }
namespace A /* prettier-ignore */ { a  .b; c  .d }
namespace A
// prettier-ignore
{ a  .b; c  .d }
namespace A.B /* prettier-ignore */ { a  .b; c  .d }
declare global /* prettier-ignore */ { let  a: b; }
declare global // prettier-ignore
{ let  a: b; let  c: d; }
declare module \"a\" /* prettier-ignore */ { let  a: b; }
declare module \"a\" // prettier-ignore
{ let  a: b; let  c: d; }
class A extends B /* prettier-ignore */ { }
class A /* prettier-ignore */ { }
interface A /* prettier-ignore */ { }
namespace A /* prettier-ignore */ { }
";

const IGNORE_COMMENTS_IN_FRONT_OF_ARROWS: &str = "x = (a  , b): D  .E /* prettier-ignore */ => c  .d;
x = (a  , b) /* prettier-ignore */ => c  .d;
x = (a  , b) /* prettier-ignore */ => { c  .d };
x = a /* prettier-ignore */ => c  .d;
x = async  (a  , b) /* prettier-ignore */ => c  .d;
x = <T  ,>(a  , b) /* prettier-ignore */ => c  .d;
x = (a  , b) => (c  , d) /* prettier-ignore */ => c  .d;
x = (a  , b) /* prettier-ignore */ => (c  , d) => c  .d;
x = (a  , b) /* prettier-ignore */ : D  .E => c  .d;
f((a  , b) /* prettier-ignore */ => c  .d);
f((a  , b): D  .E /* prettier-ignore */ => { c  .d });
function f(a  , b) /* prettier-ignore */ { c  .d }
function f(a  , b): D  .E /* prettier-ignore */ { c  .d }
type A = (a  : b) /* prettier-ignore */ => c  .d;
x = ( ) /* prettier-ignore */ => c  .d;
x = ( ) : D  .E /* prettier-ignore */ => c  .d;
f((a) => (c  , d) /* prettier-ignore */ => { c  .d });
f(e, (a) => (c  , d) /* prettier-ignore */ => { c  .d });
f((a) => (b) => (c  , d) /* prettier-ignore */ => { c  .d });
x = (a) => (c  , d) /* prettier-ignore */ => { c  .d };
f((a  ,b) /* prettier-ignore */ => (c  , d) => { c  .d });
f((a) => (c  , d) /* prettier-ignore */ => c  .d);
f((a) => (c  , d) /* prettier-ignore */ => c  .d, e);
x = f((a) => /* prettier-ignore */ (c  , d) => c  .d);
x = f((a) =>
 // prettier-ignore
 (c  , d) => c  .d);
x = (a) =>
 // prettier-ignore
 (c  , d) => c  .d;
f((a) => (c) /* prettier-ignore */ => { ddddddddddddddddd  .ddddddddddddddddddddddddddd.ddddddddddddddddddddddddddddddd });
f((a) => (c) /* prettier-ignore */ => {
 d  .d
 });
f(e, (a) => (c) /* prettier-ignore */ => {
 d  .d
 });
f((a, b) => (c) /* prettier-ignore */ => {
 d  .d
 }, e);
const middleware = applyMiddleware((storeApi) => (nextDispatch) => (action) /* prettier-ignore */ => { a  });
const middleware = applyMiddleware((storeApi) => (nextDispatch) /* prettier-ignore */ => (action) => { a  });
const middleware = applyMiddleware((storeApi) => (nextDispatch) => (action) /* prettier-ignore */ => { a  }, b);
f((storeApi) => (nextDispatch) => (action) /* prettier-ignore */ => { a  });
f(g, (storeApi) => (nextDispatch) => (action) /* prettier-ignore */ => { a  });
const middleware = (storeApi) => (nextDispatch) => (action) /* prettier-ignore */ => { a  };
const middlewareeeeeeeeeeeeeeeeeeeeeeeeee = (storeApi) => (nextDispatch) => (action) /* prettier-ignore */ => { a  };
f((aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) => (bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb) /* prettier-ignore */ => (ccccccccc) => { d  });
const middleware = applyMiddleware((storeApi) => (nextDispatch) => (actionnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn) /* prettier-ignore */ => { a  });
const middleware = applyMiddleware((storeApi) => (nextDispatch) => (action) /* prettier-ignore */ => { a (
 b, c
) });
f((a) => (b) => (c) /* prettier-ignore */ => { a (
 b, c
) });
f((a) => (b) => (c) => /* prettier-ignore */ ({ a : (
 b, c
) }));
f((a) /* prettier-ignore */ => (b) => { a (
 b, c
) });
";

const IGNORED_JSX: &str = "function f() { return (<a   /> // prettier-ignore
); }
function f() { return (<a   /> // c
); }
function f() { return (<a   /> /* prettier-ignore */); }
function f() { return (<a   />
// prettier-ignore
); }
function f() { return /* prettier-ignore */ <b  c=\"d\"
 e />; }
function f() { return ( // prettier-ignore
 <b  c=\"d\"
 e />); }
function f() { return (
 // prettier-ignore
 <b  c=\"d\"
 e />); }
function f() { return (<b  c=\"d\"
 e /> /* prettier-ignore */); }
function f() { return (<b  c=\"d\"
 e /> // prettier-ignore
 ); }
function f() { throw /* prettier-ignore */ <b  c=\"d\"
 e />; }
x = a && /* prettier-ignore */ <b  c=\"d\"
 e />;
x = a && <b  c=\"d\"
 e /> /* prettier-ignore */;
x = a && (
 // prettier-ignore
 <b  c=\"d\"
 e />);
x = /* prettier-ignore */ <b  c=\"d\"
 e />;
x = (
 // prettier-ignore
 <b  c=\"d\"
 e />);
x = () => (
 // prettier-ignore
 <b  c=\"d\"
 e />);
x = () => /* prettier-ignore */ <b  c=\"d\"
 e />;
x = a ? /* prettier-ignore */ <b  c=\"d\"
 e /> : c;
x = a ? (
 // prettier-ignore
 <b  c=\"d\"
 e />) : c;
f(/* prettier-ignore */ <b  c=\"d\"
 e />);
f((<b  c=\"d\"
 e /> // prettier-ignore
));
x = <a b={/* prettier-ignore */ <b  c=\"d\"
 e />} />;
x = <a>{/* prettier-ignore */ <b  c=\"d\"
 e />}</a>;
x = <a>{/* prettier-ignore */}
<b  c=\"d\"
 e /></a>;
function f() { return <a   /> /* prettier-ignore */; }
function f() { return <a   />; /* prettier-ignore */ }
function f() { return <a   /> // prettier-ignore
}
function f() { return <a   />; // prettier-ignore
}
function f() { return /* c */ <a   /> /* prettier-ignore */; }
function f() { return /* prettier-ignore */ <a   />; }
function f() { return (<a   />) /* prettier-ignore */; }
x = a || (
 // prettier-ignore
 <b  c=\"d\"  />);
x = a || b || (
 // prettier-ignore
 <b  c=\"d\"  />);
x = a || b || (
 // prettier-ignore
 <b  c=\"d\"
 e />);
x = (a) => (b) => (
 // prettier-ignore
 <b  c=\"d\"
 e />);
x = <a>{b && (
 // prettier-ignore
 <b  c=\"d\"
 e />)}</a>;
x = <a>{b.map((c) => (
 // prettier-ignore
 <b  c=\"d\"
 e />))}</a>;
x = <a>{b.map((c) => <b  c=\"d\"
 e /> /* prettier-ignore */)}</a>;
f((a) => (
 // prettier-ignore
 <b  c=\"d\"
 e />));
let x = (
 // prettier-ignore
 <b  c=\"d\" />);
x = { a: (
 // prettier-ignore
 <b  c=\"d\" />) };
class A { a = (
 // prettier-ignore
 <b  c=\"d\" />); }
x = [(
 // prettier-ignore
 <b  c=\"d\" />)];
x = (
 // prettier-ignore
 <b  c=\"d\" />) || a;
export default (
 // prettier-ignore
 <b  c=\"d\" />);
x = await (
 // prettier-ignore
 <b  c=\"d\" />);
x = !(
 // prettier-ignore
 <b  c=\"d\" />);
x = ( // prettier-ignore
 <b  c=\"d\" />);
x = () => ( // prettier-ignore
 <b  c=\"d\" />);
x = a && ( // prettier-ignore
 <b  c=\"d\" />);
x = (/* prettier-ignore */
 <b  c=\"d\" />);
function* f() { yield (
 // prettier-ignore
 <b  c=\"d\" />); }
f((a) => (
 // prettier-ignore
 [b,  c]));
f((a) => (
 // c
 [b,  c]));
f((a) => (
 // prettier-ignore
 <b  c />));
f((a) => (
 // prettier-ignore
 <b  c
 d />), e);
f((a) => (b) => (
 // prettier-ignore
 <b  c
 d />));
f(function () { return (
 // prettier-ignore
 <b  c
 d />) });
f((a) => (/* prettier-ignore */ <b  c
 d />));
f((a) => ( // prettier-ignore
 <b  c
 d />));
x = { a: (b) => (
 // prettier-ignore
 <b  c
 d />), c };
x = a ? (b) => (
 // prettier-ignore
 <b  c
 d />) : c;
x = a && b && (
 // prettier-ignore
 <b  c
 d />) || e;
class A { a = (
 // prettier-ignore
 <b  c />) }
class A { a = /* prettier-ignore */ <b  c /> }
class A { a = (<b  c /> /* prettier-ignore */) }
class A { a = (
 // prettier-ignore
 b  .c) }
class A { a = (<b
  c /> /* prettier-ignore */) }
x = a + (
// prettier-ignore
<b  c
/>);
x = a + (
// c
<b  c
/>);
x = (<b  c /> // prettier-ignore
);
x = (a  .b // prettier-ignore
);
x = () => (<b  c /> // prettier-ignore
);
x = () => (a  .b // prettier-ignore
);
x = a && (<b  c /> // prettier-ignore
);
x = a && (a  .b // prettier-ignore
);
f(() => (a  .c // prettier-ignore
));
x = (<b  c /> // c
);
x = { a: (<b  c /> // c
) };
x = () => (<b  c /> // c
);
class A { a = (<b  c /> // c
) }
x = [(<b  c /> // prettier-ignore
)];
x = a ? (<b  c /> // prettier-ignore
) : c;
x = await (
// prettier-ignore
<b  c />);
x = !(
// prettier-ignore
<b  c />);
x = !(
// prettier-ignore
b  .c);
const Component = (properties) => (context) => /* prettier-ignore */ <div className=\"a\"  id={properties.id} title=\"x\" />;
const Component = (properties) => (context) => /* prettier-ignore */ foo(className, \"a\"  ,id, properties.id, title, \"xxxxxx\");
const Component = (properties) => /* prettier-ignore */ <div className=\"a\"  id={properties.id} title=\"x\" />;
const Component = (properties) => (context) => /* prettier-ignore */ <a  />;
const Component = (properties) => (context) => // prettier-ignore
 <div className=\"a\"  id={properties.id} title=\"x\" />;
f((properties) => (context) => /* prettier-ignore */ <div className=\"a\"  id={properties.id} title=\"x\" />);
const Component = (properties) => (context) => /* c */ <div className=\"a\"  id={properties.id} title=\"x\" />;
";

const IGNORE_COMMENTS_IN_JSX_BRACES: &str = "<a>{/* prettier-ignore */}<d  /></a>;
<a>{/* prettier-ignore */} <d  /></a>;
<a>
{/* prettier-ignore */}

<d  /></a>;
<a>
{/* prettier-ignore */}{\" \"}
<d  /></a>;
<a>
{/* prettier-ignore */} b <d  /></a>;
<a>
{/* prettier-ignore */}{/* c */}
<d  /></a>;
<a>
{/* c */ /* prettier-ignore */}
<d  /></a>;
<a>
{/* prettier-ignore */ /* c */}
<d  /></a>;
<a>
{ // prettier-ignore
}
<d  /></a>;
<a>
{/* prettier-ignore */}
<d  />
{f  }
<d  />
</a>;
<a>text {/* prettier-ignore */}<d  b={  c}>e  <f  /></d> text</a>;
<a>
{ /* prettier-ignore */ }
<d  /></a>;
<a>
{ /* prettier-ignore
*/ }
<d  /></a>;
<a>
{
 // prettier-ignore
}
<d  /></a>;
<a>
{
 /* prettier-ignore */
}
</a>;
<a>{
 /* prettier-ignore */
}</a>;
<a b={/* prettier-ignore */ c  . d}/>;
<a>{/* c */ /* d */}</a>;
<a>
{/* prettier-ignore */}

<d  />

<d  /></a>;
<a>
{/* prettier-ignore */}
 b
<d  /></a>;
<a>
{/* prettier-ignore */}
{list.map( x => <b  />)}
</a>;
<a>{/* prettier-ignore */}
{f  }</a>;
<a>{/* prettier-ignore */}
b    c</a>;
<a>{/* prettier-ignore */}
b    c  <d  />
</a>;
<a>{/* prettier-ignore */}
{f  }
<d  />
</a>;
<a>
{/* prettier-ignore */}
<>  </>
{...d  }
</a>;
<a>
{/* prettier-ignore */}
{ // c
 }
<d  />
</a>;
";

const IGNORED_ARROW_FUNCTIONS_WITHOUT_SEMICOLONS: &str = "// prettier-ignore
a =>  b;
// prettier-ignore
async a =>  b;
// prettier-ignore
(a) =>  b;
// prettier-ignore
[a  ].b;
";

const BLOCK_COMMENTS_THAT_LEAD_THE_RIGHT_SIDE: &str = "let x /* prettier-ignore */
 = b  .c;
let x /* c */
 = b  .c;
let x /* c */ /* d */
 = b  .c;
let x // c
 = b  .c;
x /* c */
 = b  .c;
x /* prettier-ignore */
 = b  .c;
x = /* c */
 b  .c;
x = /* prettier-ignore */
 b  .c;
let x /* c
*/
 = b  .c;
let x = /* c */
 b  .c;
class A { a /* prettier-ignore */
= b  .c }
class A { a = // prettier-ignore
b  .c }
class A { a = /* c */
b  .c }
class A { a = /* prettier-ignore */ b  .c }
let x /* c */

 = b  .c;
let x /* c */
 = { b:  c };
let x /* c */
 = b  .c, d /* e */
 = f;
a.b.c /* c */
 = b  .c + d;
a = b /* c */
 = b  .c + d;
({ a /* c */
 = b  .c } = d);
x += /* c */
 b  .c;
x /* c */
+= b  .c;
type A<T extends () => D> // prettier-ignore
= B  <C>;
type A<T extends \"=\"> // prettier-ignore
 = B  <T>;
type A<T = D> // prettier-ignore
 = B  <T>;
type A /* c */ /* d */
= B  <C>;
type A /* c */

= B  <C>;
type A<T extends () => D> /* prettier-ignore */ = B  <C>;
x = a  .b as
/* prettier-ignore */ B  .C;
let x: A /* c */
 = b  .c;
type A /* c */

= B  | C;
type A // c

= B  | C;
type A /* c */

= { a: b };
type A

/* c */
= B  <C>;
type A

/* c */

= B  <C>;
type A
// c

= B  <C>;
";

const COMMENTS_AT_THE_END_OF_THE_LINE_OF_AS: &str = "x = a  .b as // c
 | B  | C;
x = a  .b as /* c */
 B  .C[];
x = a  .b as /* c */ // d
 B  .C;
x = a  .b as /* c */ // d
 // e
 B  .C;
x = a  .b as
 // e
 B  .C;
x = a  .b as /* c
 */
 B  .C;
x = a  .b as /* c */ B  .C;
x = (a  .b // c
 ) as B  .C;
f(a  .b as // c
 B  .C, d);
x = a as // c
 const;
x = a satisfies // c
 { a: b };
x = a as /* c */
 { a: b };
x = a /* c */ as // d
 B;
const x = { a: b } as // c
 const;
x = a  .b as // prettier-ignore
 // c
 B  .C;
x = <T>a  .b as // prettier-ignore
 B  .C;
return_((a as // c
 B)!);
(a as // c
 B) = c;
x = a  .b as /* prettier-ignore */
 B  .C;
x = a  .b as /* c */
 B  .C;
x = a  .b as // prettier-ignore
 B  .C;
x = a  .b as /* prettier-ignore */ B  .C;
x = a  .b as // c
 B  .C;
x = a  .b /* c */ as B  .C;
";

const COMMENTS_IN_FRONT_OF_JSX_IN_A_CHAIN: &str =
    "x = (b) => (c) /* prettier-ignore */ => <b  ><c  /></b>;
((b) => (c) /* prettier-ignore */ => <b  />)(d);
f((b) => (c) =>
 /* prettier-ignore */ <b  />);
f((b) => (c) => /* prettier-ignore */
 <b  />);
f((b) => (c) => /* prettier-ignore */ <b  />);
f((c) =>
 /* prettier-ignore */ <b  />);
f((c) => /* prettier-ignore */
 <b  />);
x = (b) => (c) => /* prettier-ignore */ <b  ><c  /></b>;
x = (b) => (c) =>
 // prettier-ignore
 <b  ><c  /></b>;
f((b) => (c) =>
 // prettier-ignore
 <b  />);
f((b) => (c) => // prettier-ignore
 <b  />);
x = (c) /* prettier-ignore */ => <b  ><c  /></b>;
f((c) /* prettier-ignore */ => <b  ><c  /></b>);
f(a, (b) => (c) => /* c */
 <b  />);
f((a) => (
 // prettier-ignore
 <b  c />));
f((a) => (
 // prettier-ignore
 <b  c
 d />), e);
f((a) => (b) => (
 // prettier-ignore
 <b  c
 d />));
f(function () { return (
 // prettier-ignore
 <b  c
 d />) });
f((a) => (/* prettier-ignore */ <b  c
 d />));
f((a) => ( // prettier-ignore
 <b  c
 d />));
x = { a: (b) => (
 // prettier-ignore
 <b  c
 d />), c };
x = a ? (b) => (
 // prettier-ignore
 <b  c
 d />) : c;
x = a && b && (
 // prettier-ignore
 <b  c
 d />) || e;
";

const IGNORED_LINKS_OF_THE_LAST_ARGUMENT: &str = "f({
  a: 1 }, (a) => (b) /* prettier-ignore */ => { c  });
f(`a
b`, (a) => (b) /* prettier-ignore */ => { c  });
f(// c
 a, (a) => (b) /* prettier-ignore */ => { c  });
f((a) => /* prettier-ignore */ (c) => { c  });
f((a) => // prettier-ignore
 (c) => { c  });
f(a, (a) => /* prettier-ignore */ (c) => { c  });
f((a) => /* prettier-ignore */ (c) => c  .d);
f((a) => /* prettier-ignore */ (c) => (d) => { c  });
f((a) => (c) => /* prettier-ignore */ (d) => { c  });
f({
  a: 1 }, (a) => /* prettier-ignore */ (b) => { c  });
x = (a) => /* prettier-ignore */ (c) => { c  };
f((a) => /* c */ (c) => { c  });
f((a) =>
 // prettier-ignore
 (c) => { c  });
";

const BLOCK_COMMENTS_BEHIND_THE_EQUALS_SIGN_OF_A_FIELD: &str = "class A { x = /* c */
 b  .c }
class A { x =
/* c */ b  .c }
class A { x = /* c */ b  .c }
class A { x = /* prettier-ignore */ b  .c }
class A { x = /* prettier-ignore */ /* c */
 b  .c }
class A { x: B  <C> = /* prettier-ignore */
 b  .c }
class A { static x = /* c */
 { b: c } }
class A { accessor x = /* c */
 { b: c } }
class A { x: B  <C> /* prettier-ignore */ = b  .c }
";

const IGNORED_DEFAULT_VALUES: &str = "const { a =
/* c */ b  .c } = x;
const { a = /* c */
 b  .c } = x;
const { a = /* prettier-ignore */
 b  .c } = x;
const { a = /* prettier-ignore */ b  .c } = x;
const { a
/* c */ = b  .c } = x;
const { a // c
 = b  .c } = x;
const { a /* c */ = b  .c } = x;
const { a = // prettier-ignore
 b  .c } = x;
function f(a =
/* c */ b  .c) {}
function f(a =
/* prettier-ignore */ b  .c) {}
function f(a = /* prettier-ignore */ b  .c) {}
function f(a = /* prettier-ignore */
 b  .c) {}
function f(a = // prettier-ignore
 b  .c) {}
function f(a /* prettier-ignore */ = b  .c) {}
function f(a: B =
// c
 b  .c) {}
({ a =
/* prettier-ignore */ b  .c } = x);
({ a: d =
/* prettier-ignore */ b  .c } = x);
[a =
/* prettier-ignore */ b  .c] = x;
class A { constructor(private a: B  <C> =
// prettier-ignore
 b  .c, d  ) {} }
class A { constructor(private a =
/* prettier-ignore */ b  .c) {} }
function f({ a =
// prettier-ignore
 b  .c, d }, [e
/* prettier-ignore */
 = f  .g]) {}
function f(a: B  <C> =
// prettier-ignore
 b  .c, d: E  <F>) {}
for (const [a =
// prettier-ignore
 b  .c] of d) {}
";

const COMMENTS_BEHIND_THE_LAST_SPECIFIER: &str = "import { a0, b0 /* c1 */
/* c2 */  } from \"c\";
import { a1, b1 // c1
/* c2 */  } from \"c\";
import { a2, b2 // c1
/* c2 */
/* c3 */ } from \"c\";
import { a3, b3 // c1
/* c2 */
} from \"c\";
import { a4, b4 // c1
// c2
} from \"c\";
import { a5, b5
/* c2 */
} from \"c\";
import { a6, b6
// c2
} from \"c\";
import { a7, b7, // c1
/* c2 */ } from \"c\";
import { a8, b8 } /* c1 */
/* c2 */ from \"c\";
import { a9, b9 } /* c1 */ from
/* c2 */ \"c\";
import { a10, b10 } from // c1
/* c2 */ \"c\";
import { a11, b11 } from
/* c2 */ \"c\";
import { a12, b12
// prettier-ignore
 } /* c2 */ from \"c\";
import { a13, b13
// c1
 } /* c2 */ from \"c\";
import { a14, b14
/* c1 */
 } /* c2 */ from \"c\";
import { a15, b15
// c1
/* c2 */ } from \"c\";
import { a16, b16 } // c1
/* c2 */ from \"c\";
export { a17, b17 // c1
/* c2 */  } from \"c\";
export { a18, b18 // c1
/* c2 */  };
import a19 // c1
/* c2 */ from \"c\";
import * as a20 // c1
/* c2 */ from \"c\";
import a21, { b21 /* c1 */
/* c2 */ } from \"c\";
import { a22, b22
// prettier-ignore
 } /* c2 */ from \"c\";
export { a23, b23  as  d23
// prettier-ignore
 } /* c2 */ from \"c\";
export { a24, b24  as  d24
// prettier-ignore
 };
import { a25, b25  as  d25 // prettier-ignore
 } /* c2 */ from \"c\";
import { a26, b26  as  d26 /* prettier-ignore */
 } /* c2 */ from \"c\";
import { a27, b27  as  d27 /* prettier-ignore */ /* c1 */ } from /* c2 */ \"c\";
import { b28  as  d28 /* prettier-ignore */ } from \"c\";
import e29, { b29  as  d29 /* prettier-ignore */ } /* c */ from \"c\" with { type: \"json\" };
export { a30, b30
// prettier-ignore
 } from // c2
 \"c\";
";

#[test]
fn a_comment_in_front_of_the_type_parameters_of_a_class_prints() {
    assert_matches_prettier("a.ts", "class A /* é */ <T> {}\nclass B // é\n<T> {}\n");
}

#[test]
fn a_chain_breaks_at_a_line_comment_behind_a_bracket() {
    assert_matches_prettier("a.js", LINE_COMMENTS_BEHIND_A_BRACKET);
}

#[test]
fn a_line_comment_behind_the_body_of_a_statement_does_not_break_the_line() {
    assert_matches_prettier("a.js", LINE_COMMENTS_IN_FRONT_OF_A_GUARD);
    assert_same(
        r#"{"endOfLine":"auto","semi":false}"#,
        "a.js",
        LINE_COMMENTS_IN_FRONT_OF_A_GUARD,
    );
}

#[test]
fn a_comment_beside_a_type_annotation_stays_there() {
    assert_matches_prettier("annotations.ts", COMMENTS_AROUND_TYPE_ANNOTATIONS);
}

#[test]
fn a_comment_before_an_operator_at_the_start_of_a_line_keeps_its_two_spaces() {
    for end in ["\n", "\r\n"] {
        assert_same(
            r#"{"endOfLine":"auto","experimentalOperatorPosition":"start"}"#,
            "operators.js",
            &COMMENTS_BEFORE_OPERATORS.replace('\n', end),
        );
    }
}

#[test]
fn a_comment_in_a_member_chain_stays_on_its_side_of_the_dot() {
    assert_matches_prettier("chains.js", COMMENTS_IN_MEMBER_CHAINS);
}

#[test]
fn a_line_comment_behind_an_assignment_operator_stays_with_a_member() {
    assert_matches_prettier("operators.js", COMMENTS_BEHIND_ASSIGNMENT_OPERATORS);
}

#[test]
fn a_comment_in_front_of_a_computed_member_breaks_the_chain() {
    assert_matches_prettier("computed.js", COMMENTS_IN_FRONT_OF_COMPUTED_MEMBERS);
}

#[test]
fn a_line_comment_behind_a_callee_breaks_what_is_in_front_of_it() {
    assert_matches_prettier("callees.js", COMMENTS_BEHIND_CALLEES);
}

#[test]
fn an_expression_in_a_type_cast_breaks_as_if_it_had_no_parent() {
    assert_matches_prettier("casts.jsx", BROKEN_TYPE_CASTS);
}

#[test]
fn a_comment_in_front_of_a_union_is_indented_with_it() {
    assert_matches_prettier("union.ts", UNION_COMMENTS);
}

#[test]
fn a_comment_in_an_empty_export_goes_in_front_of_the_braces() {
    assert_matches_prettier("exports.ts", EMPTY_EXPORTS);
}

#[test]
fn a_comment_in_the_empty_parameters_of_the_last_argument_keeps_it_hugged() {
    assert_matches_prettier("parameters.ts", EMPTY_PARAMETERS);
}

#[test]
fn a_comment_at_the_end_of_an_exported_signature_goes_behind_the_semicolon() {
    assert_matches_prettier("exported.ts", EXPORTED_SIGNATURES);
}

#[test]
fn a_comment_around_the_first_holes_leads_the_first_element() {
    assert_matches_prettier("holes.js", COMMENTS_BEHIND_A_HOLE);
}

#[test]
fn a_comment_on_its_own_line_in_dropped_parentheses_stays_with_the_statement() {
    assert_matches_prettier("dropped.js", COMMENTS_IN_DROPPED_PARENTHESES);
}

#[test]
fn a_comment_behind_a_number_in_brackets_does_not_break_them() {
    assert_matches_prettier("brackets.js", COMMENTS_BEHIND_A_NUMBER_IN_BRACKETS);
}

#[test]
fn a_comment_behind_a_separator_passes_those_in_front_of_it() {
    assert_matches_prettier("separators.js", COMMENTS_AROUND_A_SEPARATOR);
}

#[test]
fn a_comment_in_dropped_parentheses_behind_an_equals_sign_stays_on_its_line() {
    assert_matches_prettier("equals.js", COMMENTS_IN_PARENTHESES_BEHIND_AN_EQUALS_SIGN);
}

#[test]
fn a_comment_of_several_lines_leads_the_whole_union() {
    assert_matches_prettier("union.ts", BLOCK_COMMENTS_AROUND_A_UNION);
}

#[test]
fn an_ignore_comment_behind_the_equals_sign_of_a_union_ignores_its_first_member() {
    assert_formats_to(
        "union.ts",
        "type K = // prettier-ignore\n| L   |   M;\n",
        "type K =\n  // prettier-ignore\n  L | M;\n",
    );
}

#[test]
fn a_comment_makes_an_empty_last_argument_breakable() {
    assert_matches_prettier("a.js", COMMENTS_AROUND_AN_EMPTY_LAST_ARGUMENT);
}

#[test]
fn a_comment_in_front_of_type_parameters_stays_there() {
    assert_matches_prettier("a.ts", COMMENTS_IN_FRONT_OF_TYPE_PARAMETERS);
}

#[test]
fn a_comment_inside_a_type_cast_does_not_move_the_cast() {
    assert_matches_prettier("a.js", COMMENTS_IN_A_TYPE_CAST);
}

#[test]
fn a_comment_in_the_parentheses_behind_a_computed_callee_stays_there() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_A_COMPUTED_CALLEE);
}

#[test]
fn a_suppressed_catch_parameter_keeps_its_parentheses() {
    assert_matches_prettier("a.ts", SUPPRESSED_CATCH_PARAMETERS);
}

#[test]
fn a_suppressed_operand_keeps_the_parentheses_that_it_needs() {
    assert_matches_prettier(
        "a.ts",
        "(a ? b  :  c // prettier-ignore
)(m);
(await  d // prettier-ignore
)();
new (a().b // prettier-ignore
)(c);
(a  ||  b // prettier-ignore
).c;
type A = (B  &  C // prettier-ignore
)[];
type A = (() =>  B // prettier-ignore
)[];
type A = (keyof  B // prettier-ignore
)[];
(() =>  a() // prettier-ignore
)();
",
    );
}

#[test]
fn the_comments_of_an_empty_slot_in_a_for_head_print_where_prettier_puts_them() {
    assert_matches_prettier("a.js", COMMENTS_IN_FOR_HEADS);
}

#[test]
fn brackets_do_not_break_at_a_line_comment_in_a_chain() {
    assert_matches_prettier("a.js", LINE_COMMENTS_BEHIND_BRACKETS);
}

#[test]
fn a_type_comment_takes_only_comments_that_prettier_joins_with_it() {
    assert_matches_prettier("a.js", COMMENTS_IN_FRONT_OF_A_TYPE_COMMENT);
}

#[test]
fn an_operand_in_its_own_parentheses_is_no_type_cast() {
    assert_matches_prettier("a.js", TYPE_CASTS_THAT_START_WITH_PARENTHESES);
}

#[test]
fn a_line_comment_behind_default_stays_on_its_line() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_DEFAULT);
}

#[test]
fn a_comment_on_its_own_line_in_front_of_brackets_goes_into_them() {
    assert_matches_prettier("a.js", OWN_LINE_COMMENTS_IN_FRONT_OF_BRACKETS);
}

#[test]
fn all_comments_of_the_line_in_front_of_a_semicolon_move_with_it() {
    assert_matches_prettier("a.js", COMMENTS_WITH_COMMENTS_AROUND_A_SEMICOLON);
}

#[test]
fn a_no_break_space_does_not_join_two_comments() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_NO_BREAK_SPACES);
}

#[test]
fn a_type_cast_does_not_call_the_line_above_it() {
    assert_matches_prettier("a.js", TYPE_CASTS_THAT_START_A_LINE);
}

#[test]
fn a_chain_with_a_type_cast_in_its_arguments_breaks() {
    assert_matches_prettier("a.js", CHAINS_WITH_TYPE_CASTS);
}

#[test]
fn a_comment_above_a_member_leads_the_whole_expression() {
    assert_matches_prettier("a.ts", COMMENTS_ABOVE_A_MEMBER);
}

#[test]
fn a_blank_line_behind_a_comment_between_specifiers_goes_away() {
    assert_matches_prettier("a.ts", COMMENTS_BETWEEN_SPECIFIERS);
}

#[test]
fn a_comment_in_dropped_parentheses_stays_with_its_operand() {
    assert_matches_prettier("a.ts", COMMENTS_IN_FLATTENED_CHAINS);
}

#[test]
fn a_comment_behind_jsx_stays_in_the_parentheses() {
    assert_matches_prettier("a.tsx", COMMENTS_BEHIND_JSX);
}

#[test]
fn a_block_comment_above_a_member_does_not_end_a_return() {
    assert_formats_to(
        "a.js",
        "function f() {\n  return a\n    /* b\n     */ .c++;\n}\n",
        "function f() {\n  return (\n    /* b\n     */ a.c++\n  );\n}\n",
    );
}

#[test]
fn a_line_break_behind_a_comment_in_front_of_else_stays() {
    assert_matches_prettier("a.ts", COMMENTS_IN_FRONT_OF_ELSE);
}

#[test]
fn a_comment_behind_the_last_parameter_of_a_method_without_a_body_trails_it() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_THE_LAST_PARAMETER);
}

#[test]
fn a_comment_in_the_head_of_a_class_stays_in_place() {
    assert_matches_prettier("a.ts", COMMENTS_IN_THE_HEAD_OF_A_CLASS);
}

#[test]
fn a_comment_behind_a_property_name_leads_the_union() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_A_PROPERTY_NAME);
}

#[test]
fn a_comment_in_an_empty_argument_belongs_to_the_argument() {
    assert_matches_prettier("a.ts", COMMENTS_IN_EMPTY_ARGUMENTS);
}

#[test]
fn a_block_comment_behind_the_only_type_argument_does_not_break_the_line() {
    assert_matches_prettier("a.ts", BLOCK_COMMENTS_BEHIND_A_TYPE_ARGUMENT);
}

#[test]
fn comments_behind_the_parent_of_jsx_stay_out_of_its_parentheses() {
    assert_matches_prettier("a.tsx", COMMENTS_BEHIND_THE_PARENT_OF_JSX);
}

#[test]
fn several_comments_around_the_object_of_a_member_keep_their_order() {
    assert_matches_prettier("a.ts", COMMENTS_ABOVE_A_MEMBER_IN_ORDER);
}

#[test]
fn comments_stay_in_the_parentheses_of_an_optional_chain() {
    assert_matches_prettier("a.ts", COMMENTS_IN_AN_OPTIONAL_CHAIN);
}

#[test]
fn comments_leave_the_parentheses_of_an_optional_chain_in_javascript() {
    assert_matches_prettier("a.js", COMMENTS_IN_AN_OPTIONAL_CHAIN_IN_JS);
}

#[test]
fn a_comment_above_a_returned_assignment_adds_one_pair_of_parentheses() {
    assert_matches_prettier("a.ts", COMMENTS_ABOVE_A_RETURNED_ASSIGNMENT);
}

#[test]
fn comments_around_the_comma_of_a_specifier_keep_their_order() {
    assert_matches_prettier("a.ts", COMMENTS_AROUND_THE_COMMA_OF_A_SPECIFIER);
}

#[test]
fn a_comment_behind_the_last_member_breaks_a_union_where_prettier_does() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_THE_LAST_MEMBER_OF_A_UNION);
}

#[test]
fn a_type_cast_behind_a_label_stays_there() {
    assert_matches_prettier("a.js", TYPE_CASTS_BEHIND_A_LABEL);
}

#[test]
fn a_type_cast_in_front_of_a_suppression_comment_keeps_its_parentheses() {
    assert_formats_to(
        "a.js",
        "/** @type {T} */ (a)
// prettier-ignore
.b.c();
/** @type {T} */ (a)
// prettier-ignore
.b.c().d().e();
",
        "/** @type {T} */ (a).b // prettier-ignore
  .c();
/** @type {T} */ (a).b // prettier-ignore
  .c()
  .d()
  .e();
",
    );
}

#[test]
fn a_comment_with_line_breaks_in_a_closing_tag_ends_its_line() {
    assert_matches_prettier("a.tsx", COMMENTS_IN_A_CLOSING_TAG);
}

#[test]
fn a_suppression_comment_behind_jsx_leaves_its_parentheses() {
    assert_matches_prettier("a.jsx", SUPPRESSION_COMMENTS_BEHIND_JSX);
}

#[test]
fn comments_above_a_member_in_a_default_value_settle() {
    assert_matches_prettier("a.ts", COMMENTS_IN_DEFAULT_VALUES);
}

#[test]
fn a_comment_in_front_of_a_separator_leads_what_follows_the_one_behind_it() {
    assert_matches_prettier("a.js", COMMENTS_IN_FRONT_OF_A_SEPARATOR);
}

#[test]
fn a_block_comment_behind_an_equals_sign_stays_on_its_line_if_the_value_fits() {
    assert_matches_prettier("a.ts", BLOCK_COMMENTS_BEHIND_AN_EQUALS_SIGN);
}

#[test]
fn a_block_comment_behind_the_equals_sign_of_a_class_property_goes_in_front() {
    assert_matches_prettier("a.ts", BLOCK_COMMENTS_BEHIND_A_CLASS_PROPERTY_NAME);
}

#[test]
fn a_line_comment_right_behind_an_operand_breaks_behind_the_operator() {
    assert_matches_prettier("a.js", LINE_COMMENTS_RIGHT_BEHIND_AN_OPERAND);
}

#[test]
fn comments_at_the_end_of_a_method_without_a_body_stay_in_order() {
    assert_matches_prettier("a.ts", COMMENTS_AT_THE_END_OF_A_METHOD_WITHOUT_A_BODY);
}

#[test]
fn a_comment_in_front_of_empty_parentheses_adds_none_around_an_operand() {
    assert_matches_prettier("a.js", COMMENTS_IN_FRONT_OF_EMPTY_PARENTHESES);
}

#[test]
fn comments_behind_parenthesised_jsx_stay_in_place() {
    assert_matches_prettier("a.jsx", COMMENTS_BEHIND_PARENTHESISED_JSX);
}

#[test]
fn a_comment_in_an_optional_chain_leads_the_value_of_a_property() {
    assert_matches_prettier("a.js", COMMENTS_IN_AN_OPTIONAL_CHAIN_OF_A_PROPERTY);
}

#[test]
fn a_block_comment_moves_with_the_line_comment_behind_it() {
    assert_matches_prettier("a.js", BLOCK_COMMENTS_IN_FRONT_OF_A_LINE_COMMENT);
}

#[test]
fn a_comment_that_ignores_the_type_of_a_property_stays() {
    assert_matches_prettier("a.ts", IGNORED_TYPES_OF_PROPERTIES);
}

#[test]
fn a_block_comment_behind_a_comma_goes_below_the_line_comment_in_front_of_it() {
    assert_matches_prettier("a.js", BLOCK_COMMENTS_BEHIND_A_COMMA);
}

#[test]
fn comments_on_both_sides_of_an_equals_sign_stay_there() {
    assert_matches_prettier("a.js", COMMENTS_ON_BOTH_SIDES_OF_AN_EQUALS_SIGN);
}

#[test]
fn a_comment_behind_a_check_for_a_private_name_stays_in_front_of_the_operator() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_A_CHECK_FOR_A_PRIVATE_NAME);
}

#[test]
fn comments_in_a_nullable_type_stay_in_its_parentheses() {
    assert_matches_prettier("a.ts", COMMENTS_IN_A_NULLABLE_TYPE);
}

#[test]
fn a_comment_above_the_parentheses_of_new_breaks_behind_the_equals_sign() {
    assert_matches_prettier("a.js", COMMENTS_ABOVE_THE_PARENTHESES_OF_NEW);
}

#[test]
fn no_empty_line_goes_between_a_comment_and_empty_parentheses() {
    assert_matches_prettier("a.js", EMPTY_LINES_AROUND_A_COMMENT_ABOVE_PARENTHESES);
}

#[test]
fn comments_behind_a_callee_in_parentheses_keep_their_lines() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_A_CALLEE_IN_PARENTHESES);
}

#[test]
fn long_members_break_inside_a_type_cast() {
    assert_matches_prettier("a.js", TYPE_CASTS_WITH_LONG_MEMBERS);
}

#[test]
fn comments_around_new_without_arguments_match_prettier() {
    assert_matches_prettier("a.ts", COMMENTS_AROUND_NEW_WITHOUT_ARGUMENTS);
}

#[test]
fn a_type_cast_behind_a_logical_operator_goes_on_its_own_line() {
    assert_matches_prettier("a.js", TYPE_CASTS_BEHIND_A_LOGICAL_OPERATOR);
}

#[test]
fn the_branches_of_a_ternary_in_a_type_cast_are_indented() {
    assert_matches_prettier("a.js", TERNARIES_IN_A_TYPE_CAST);
}

#[test]
fn an_arrow_behind_a_comment_in_a_chain_stays_on_its_line() {
    assert_matches_prettier("a.js", ARROWS_BEHIND_A_COMMENT_IN_A_CHAIN);
}

#[test]
fn comments_around_the_equals_sign_of_a_property_stay_together() {
    assert_matches_prettier("a.js", COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_PROPERTY);
}

#[test]
fn nestled_comments_are_one_type_comment() {
    assert_matches_prettier("a.js", NESTLED_TYPE_COMMENTS);
}

#[test]
fn an_arrow_chain_with_a_comment_breaks_out_of_the_parentheses() {
    assert_matches_prettier("a.js", ARROW_CHAINS_WITH_COMMENTS_AS_ARGUMENTS);
}

#[test]
fn line_comments_around_the_equals_sign_of_a_property_break_behind_it() {
    assert_matches_prettier("a.js", LINE_COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_PROPERTY);
}

#[test]
fn jsx_in_a_type_cast_behind_a_logical_operator_is_indented() {
    assert_matches_prettier("a.jsx", JSX_IN_A_TYPE_CAST);
}

#[test]
fn an_ignored_left_side_of_a_loop_stays_as_it_is() {
    assert_matches_prettier("a.js", IGNORED_LEFT_SIDES_OF_A_LOOP);
}

#[test]
fn new_without_arguments_takes_no_comment_behind_it() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_NEW_WITHOUT_ARGUMENTS);
}

#[test]
fn a_type_cast_in_a_jsx_conditional_keeps_its_parentheses() {
    assert_matches_prettier("a.jsx", TYPE_CASTS_IN_JSX_CONDITIONALS);
}

#[test]
fn a_comment_behind_the_colon_of_an_ignored_type_prints_once() {
    assert_formats_to(
        "a.ts",
        "interface A { a: // c1
 B // prettier-ignore
; b }
",
        "interface A {
  a: // c1
  B; // prettier-ignore
  b;
}
",
    );
}

#[test]
fn the_brackets_of_new_break_in_front_of_a_comment() {
    assert_matches_prettier("a.ts", BRACKETS_OF_NEW);
}

#[test]
fn a_line_comment_behind_an_ignore_comment_breaks_the_parentheses_of_jsx() {
    assert_matches_prettier("a.jsx", IGNORE_COMMENTS_BEHIND_JSX_IN_PARENTHESES);
}

#[test]
fn an_html_comment_is_a_line_comment() {
    let options = r#"{"endOfLine":"auto"}"#;
    for text in [
        "(a <!-- c1\n); <!-- c2\n",
        "/** @type {T} */ ( /* prettier-ignore */ (a).b <!-- c3\n)();\n",
        "/** @type {T} */ (\n  /* prettier-ignore */ (a).b <!-- c3\n)();\n",
    ] {
        assert_same(options, "a.cjs", text);
    }
}

#[test]
fn an_ignored_left_side_of_a_loop_keeps_its_parentheses() {
    assert_matches_prettier("a.js", IGNORED_LEFT_SIDES_IN_PARENTHESES);
}

#[test]
fn an_ignored_expression_on_several_lines_does_not_break_what_is_around_it() {
    assert_matches_prettier("a.js", IGNORED_EXPRESSIONS_ON_SEVERAL_LINES);
}

#[test]
fn jsx_in_a_type_cast_makes_no_jsx_conditional() {
    assert_matches_prettier("a.jsx", JSX_IN_TYPE_CASTS);
}

#[test]
fn an_ignore_comment_behind_parameters_does_not_ignore_them() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_BEHIND_PARAMETERS);
}

#[test]
fn an_ignore_comment_at_the_end_of_a_condition_is_obeyed() {
    assert_matches_prettier("a.js", IGNORED_CONDITIONS);
}

#[test]
fn ignored_code_on_several_lines_breaks_what_is_around_it_in_markdown() {
    let code = "foo(/* prettier-ignore */ a(b,\n c), d);\n";
    let fence = format!("```js\n{code}```\n");
    let in_list = format!("- x\n\n  {}", fence.replace('\n', "\n  ").trim_end());
    let in_template = format!(
        "markdown`\n  {}\n`;\n",
        fence.replace('`', "\\`").replace('\n', "\n  ").trim_end()
    );
    let options = r#"{"endOfLine":"auto"}"#;
    assert_same(options, "a.md", &format!("{fence}\n{in_list}\n"));
    assert_same(options, "a.js", &in_template);
    assert_same(
        options,
        "a.vue",
        &format!(
            "<template>\n  <a :b='f(/* prettier-ignore */ a(\"x\",\n cccc), dddd)' />\n</template>\n<script>\n{code}</script>\n"
        ),
    );
}

#[test]
fn an_ignore_comment_behind_an_expression_is_obeyed() {
    assert_matches_prettier("a.jsx", IGNORE_COMMENTS_BEHIND_EXPRESSIONS);
}

#[test]
fn an_ignore_comment_behind_a_type_is_obeyed() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_BEHIND_TYPES);
}

#[test]
fn an_ignore_comment_below_an_expression_is_obeyed() {
    assert_matches_prettier("a.jsx", IGNORE_COMMENTS_BELOW_EXPRESSIONS);
}

#[test]
fn an_ignore_comment_below_a_type_is_obeyed() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_BELOW_TYPES);
}

#[test]
fn an_ignore_comment_above_a_union_ignores_its_first_member() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_ABOVE_UNIONS);
}

#[test]
fn an_ignore_comment_before_a_semicolon_ignores_what_it_trails() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_BEFORE_SEMICOLONS);
}

#[test]
fn a_comment_behind_jsx_stays_in_front_of_the_colon() {
    assert_matches_prettier("a.jsx", COMMENTS_BEHIND_JSX_IN_CONDITIONALS);
}

#[test]
fn ignored_jsx_behind_return_throw_or_yield_gets_parentheses() {
    assert_matches_prettier("a.jsx", IGNORED_JSX_BEHIND_KEYWORDS);
}

#[test]
fn an_ignore_comment_in_front_of_a_block_is_obeyed() {
    assert_matches_prettier("a.js", IGNORE_COMMENTS_IN_FRONT_OF_BLOCKS);
}

#[test]
fn an_ignore_comment_around_as_or_satisfies_stays_on_its_side() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_AROUND_AS);
}

#[test]
fn a_line_comment_behind_a_type_name_ends_the_line_of_a_union() {
    assert_matches_prettier("a.ts", LINE_COMMENTS_BEHIND_TYPE_NAMES);
}

#[test]
fn an_ignore_comment_in_parentheses_is_obeyed() {
    assert_matches_prettier("a.js", IGNORE_COMMENTS_IN_PARENTHESES);
}

#[test]
fn an_ignored_arrow_body_stays_as_it_is() {
    assert_matches_prettier("a.js", IGNORED_ARROW_BODIES);
}

#[test]
fn a_comment_behind_an_ignored_statement_stays_in_the_block() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_IGNORED_STATEMENTS);
}

#[test]
fn an_ignored_type_cast_keeps_its_parentheses() {
    assert_matches_prettier("a.jsx", IGNORED_TYPE_CASTS);
}

#[test]
fn a_type_comment_in_a_conditional_stays_with_the_operand_behind_it() {
    assert_matches_prettier("a.jsx", TYPE_COMMENTS_IN_CONDITIONALS);
}

#[test]
fn an_ignore_comment_behind_a_signature_ignores_its_type() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_BEHIND_SIGNATURES);
}

#[test]
fn an_ignored_body_of_an_arrow_without_parameters_stays_as_it_is() {
    assert_matches_prettier("a.js", IGNORED_BODIES_OF_ARROWS_WITHOUT_PARAMETERS);
}

#[test]
fn an_ignore_comment_in_parentheses_ignores_the_last_part() {
    assert_matches_prettier("a.js", IGNORE_COMMENTS_BEHIND_LAST_PARTS);
}

#[test]
fn an_ignore_comment_behind_an_operator_ignores_the_left_side() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_BEHIND_OPERATORS);
}

#[test]
fn an_ignore_comment_in_front_of_an_operator_ignores_the_left_side() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_IN_FRONT_OF_OPERATORS);
}

#[test]
fn an_ignore_comment_in_front_of_a_block_ignores_it() {
    assert_matches_prettier("a.js", IGNORE_COMMENTS_IN_FRONT_OF_MORE_BLOCKS);
}

#[test]
fn an_ignore_comment_behind_a_decorator_ignores_it() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_BEHIND_DECORATORS);
}

#[test]
fn an_ignore_comment_in_the_parentheses_of_an_optional_chain_stays_there() {
    assert_matches_prettier("a.ts", "(a  ?.b /* prettier-ignore */).d;\n");
}

#[test]
fn a_comment_behind_the_last_member_of_the_union_of_a_rest_element_does_not_break_it() {
    assert_matches_prettier("a.ts", COMMENTS_IN_UNIONS_OF_REST_ELEMENTS);
}

#[test]
fn ignored_code_keeps_the_parentheses_it_needs() {
    for (text, expected) in [
        (
            "export default (function a( ) {}  (b) /* prettier-ignore */);",
            "export default (function a( ) {}  (b)); /* prettier-ignore */",
        ),
        (
            "(function a( ) {}  (b) /* prettier-ignore */).c;",
            "(function a( ) {}  (b)) /* prettier-ignore */.c;",
        ),
        (
            "(class a { }  [b] /* prettier-ignore */).c;",
            "(class a { }  [b]) /* prettier-ignore */.c;",
        ),
        (
            "({ a:  b }  .c /* prettier-ignore */).d;",
            "({ a:  b }  .c) /* prettier-ignore */.d;",
        ),
        (
            "(let  [a] /* prettier-ignore */) = b;",
            "(let  [a]) /* prettier-ignore */ = b;",
        ),
        (
            "(let /* c */ [a] /* prettier-ignore */) = b;",
            "(let /* c */ [a]) /* prettier-ignore */ = b;",
        ),
        (
            "x = () => ({ a:  b }  .c /* prettier-ignore */);",
            "x = () => ({ a:  b }  .c); /* prettier-ignore */",
        ),
        (
            "for ((let  .a /* prettier-ignore */) of b);",
            "for ((let  .a) /* prettier-ignore */ of b);",
        ),
        (
            "for ((let  [a] /* prettier-ignore */) in b);",
            "for ((let  [a]) /* prettier-ignore */ in b);",
        ),
        (
            "(async  function ( ) {}  .a /* prettier-ignore */).b;",
            "(async  function ( ) {}  .a) /* prettier-ignore */.b;",
        ),
        (
            "x = (a) => ({ b:  1 }[a]  ?.c /* prettier-ignore */ .d);",
            "x = (a) => ({ b:  1 }[a]  ?.c /* prettier-ignore */.d);",
        ),
        (
            "(function ( ) {}  ?.a /* prettier-ignore */ .b);",
            "(function ( ) {}  ?.a /* prettier-ignore */.b);",
        ),
        (
            "(async /* c */ function ( ) {}  .a /* prettier-ignore */).b;",
            "(async /* c */ function ( ) {}  .a) /* prettier-ignore */.b;",
        ),
    ] {
        assert_formats_to("a.js", &format!("{text}\n"), &format!("{expected}\n"));
    }
    assert_matches_prettier("a.ts", "(let  as B /* prettier-ignore */);\n");
    assert_formats_to(
        "a.ts",
        "(@a class { }  .b /* prettier-ignore */).c;\n",
        "(@a class { }  .b) /* prettier-ignore */.c;\n",
    );
}

#[test]
fn comments_behind_an_ignored_member_or_directive_stay_in_the_block() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_IGNORED_MEMBERS);
}

#[test]
fn an_ignored_type_cast_in_a_type_cast_keeps_its_parentheses() {
    assert_matches_prettier("a.js", IGNORED_NESTED_TYPE_CASTS);
}

#[test]
fn a_comment_around_an_equals_sign_belongs_to_the_side_prettier_gives_it_to() {
    assert_matches_prettier("a.ts", COMMENTS_AROUND_EQUALS_SIGNS);
}

#[test]
fn an_ignore_comment_at_the_end_of_the_line_of_as_ignores_the_left_side() {
    assert_matches_prettier(
        "a.ts",
        "x = (a  || b // prettier-ignore\n) as C;\nx = a  .b satisfies // prettier-ignore\n C  .D;\n",
    );
}

#[test]
fn an_ignore_comment_in_a_chain_of_operators_ignores_nothing() {
    assert_matches_prettier("a.js", IGNORE_COMMENTS_IN_CHAINS_OF_OPERATORS);
}

#[test]
fn an_ignore_comment_in_front_of_the_semicolon_of_a_member_ignores_its_type() {
    assert_matches_prettier("a.ts", IGNORED_TYPES_OF_MEMBERS);
}

#[test]
fn an_ignored_member_without_a_semicolon_ends_its_line() {
    assert_formats_to(
        "a.ts",
        "type A = { a:  B /* prettier-ignore */\n c:  D };\n",
        "type A = {\n  a:  B /* prettier-ignore */\n  c: D;\n};\n",
    );
}

#[test]
fn a_line_comment_in_the_parentheses_of_a_union_ignores_its_last_member() {
    assert_matches_prettier("a.ts", IGNORED_LAST_MEMBERS_OF_UNIONS);
}

#[test]
fn an_ignore_comment_in_front_of_a_body_with_members_is_obeyed() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_IN_FRONT_OF_MEMBERS);
}

#[test]
fn an_ignore_comment_in_front_of_an_arrow_ignores_the_function() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_IN_FRONT_OF_ARROWS);
}

#[test]
fn ignored_jsx_prints_like_other_ignored_code() {
    assert_matches_prettier("a.jsx", IGNORED_JSX);
}

#[test]
fn an_ignore_comment_in_braces_ignores_only_the_element_behind_it() {
    assert_matches_prettier("a.jsx", IGNORE_COMMENTS_IN_JSX_BRACES);
}

#[test]
fn without_semicolons_an_ignored_arrow_function_needs_none_in_front_of_it() {
    assert_matches_prettier("a.js", IGNORED_ARROW_FUNCTIONS_WITHOUT_SEMICOLONS);
}

#[test]
fn an_arrow_ignored_in_its_head_keeps_the_semicolon_in_front_of_its_parenthesis() {
    let options = r#"{"semi":false,"arrowParens":"avoid"}"#;
    let rasp = Path::new(env!("CARGO_BIN_EXE_rasp"));
    let expected =
        "a\n;(b  ) /* prettier-ignore */ => c  .d\ne\nb  /* prettier-ignore */ => c  .d\n";
    let source =
        "a;\n(b  ) /* prettier-ignore */ => c  .d;\ne;\nb  /* prettier-ignore */ => c  .d;\n";
    for text in [source, expected] {
        assert_eq!(
            format_stdin(rasp, &["fmt"], options, "a.js", text),
            expected
        );
    }
}

#[test]
fn a_block_comment_that_ends_its_line_leads_the_right_side() {
    assert_matches_prettier("a.ts", BLOCK_COMMENTS_THAT_LEAD_THE_RIGHT_SIDE);
}

#[test]
fn a_comment_at_the_end_of_the_line_of_as_stays_at_the_expression() {
    assert_matches_prettier("a.ts", COMMENTS_AT_THE_END_OF_THE_LINE_OF_AS);
}

#[test]
fn a_comment_in_front_of_jsx_in_a_chain_of_arrows_breaks_like_prettier() {
    assert_matches_prettier("a.jsx", COMMENTS_IN_FRONT_OF_JSX_IN_A_CHAIN);
}

#[test]
fn an_ignored_link_in_the_last_argument_stays_as_it_is_where_it_is_hugged() {
    assert_matches_prettier("a.js", IGNORED_LINKS_OF_THE_LAST_ARGUMENT);
}

#[test]
fn an_ignore_comment_that_ends_the_line_of_a_field_does_not_ignore_its_value() {
    assert_matches_prettier("a.ts", BLOCK_COMMENTS_BEHIND_THE_EQUALS_SIGN_OF_A_FIELD);
}

#[test]
fn an_ignore_comment_on_its_own_line_ignores_the_whole_default_value() {
    assert_matches_prettier("a.ts", IGNORED_DEFAULT_VALUES);
}

#[test]
fn comments_behind_the_last_specifier_stay_with_it_or_lead_the_source() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_THE_LAST_SPECIFIER);
}

#[test]
fn a_long_comment_in_front_of_a_semicolon_leaves_the_names_on_one_line() {
    assert_matches_prettier("a.js", LONG_COMMENTS_BEHIND_NAMES_WITHOUT_VALUES);
}

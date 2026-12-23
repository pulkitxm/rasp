#![cfg(feature = "js")]

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const COMMENTS_AROUND_SEPARATORS_BEHIND_A_BRACKET: &str = "[a];
b()
// c
; // d

e;
[f](g
// h
, // i

j);
[k](l

// m
, // n
o);
p(q

// r
, // s
t);
u = [v

// w
, // x
y, y()];
u = [v
// w
, // x

y, y()];
";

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

const EXPERIMENTAL_TERNARIES_IN_JSX: &str =
    "x = <div>{a ? (b ? <c/> : <d><e/><f/></d>) : <g/>}</div>;
x = <div>{a ? (b ? <c/> : <d/>) : <e><f/><g/></e>}</div>;
x = /**
 * a
 */ b ? -1 : {};
x = <a.b/> ? c : ddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd;
";

const ARGUMENTS_OF_WIDE_CHARACTERS: &str =
    "const aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa = bbbbbbbbb(\"日本語日本語日本語日日日日日\");
const aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa = bbbbbbbbb(日本語日本語日本語日日日日日);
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

const TYPE_COMMENTS_IN_FRONT_OF_PARENTHESES: &str = "if /** @type {T} */(a) b;
while /** @type {T} */(a && b) c;
switch /** @type {T} */((a).b) {}
do {} while /** @type {T} */(a);
f /** @type {T} */(a);
f /** @type {T} */((a));
f.g /** @type {T} */((a), b).c();
new F /** @type {T} */(a);
import /** @type {T} */(a);
function h /** @type {T} */(a) {}
if /* c */ /** @type {T} */ (a) b;
b(); // the end.
/** @type {T} */ (a).b = c;
function i() { // the end.
return /** @type {T} */ (a); }
let d
/** @type {T} */ (a).b = c
";

const COMMENTS_BEHIND_ASYNC: &str = "a = async /* b */ (c) => c;
a = async /* b */ c => c;
a = async /* b */ <T,>(c) => c;
a = async <T,>/* b */ (c) => c;
a = async /* b */ () => c;
a = async /* b */ () => { c };
a = async /* b */ (): Promise<d> => c;
a = async /* b */ ({ c }) => async /* d */ (...e) => 1;
f(async /* b */ (c) => { d });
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

const COMMENTS_BEHIND_A_COMPUTED_CALLEE: &str = "x = a[c](/* d */).e(f);
a.b.c[\"d\"](/* d */).e(f).g(h);
a.b.c[0](/* d */).e(f).g(h);
a.b.c[d](/* d */ e).e(f).g(h);
";

const COMPUTED_MEMBERS_IN_A_CHAIN: &str = "x = this.a[b][c]() // d
  .catch((err) => err);
x = e.a[c][d]().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
x = this.a[B].d().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
x = this.a[b].d().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
x = this.a[\"b\"][d]().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
x = this.a.#B.d().aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa().bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb();
";

const COMMENTS_AROUND_AN_EMPTY_LAST_ARGUMENT: &str = "x.reduce((a, b) => { c; d }, /* one */ {});
x.reduce((a, b) => { c; d }, /* two */ []);
x.reduce((a, b) => { c; d }, {} /* three */);
x.reduce((a, b) => { c; d }, /* four */ e);
";

const COMMENTS_BEHIND_AN_ARROW: &str = "get = (a) => /* one */ { b; c };
d = { e: (f) => /* two */ { g; h } };
";

const BLOCK_COMMENTS_BEHIND_A_METHOD_NAME: &str = "class A { b /* one
two */ (c, d = e) { f }
constructor /** three
four */ (g) { h } }
";

const COMMENTS_IN_FRONT_OF_TYPE_PARAMETERS: &str = "class A /* one */ <T> extends B {}
interface C/* two */ <T, U> {}
d/* three */ <T>(e);
new F/* four */ <T>(g);
";

const COMMENTS_IN_AN_IMPORT_TYPE: &str = "let a: import(/* one */ \"b\" /* two */).C<D>;
let e: import(\"f\" // three
).G;
let h: import(/* four */ \"i\", { with: { \"resolution-mode\": \"import\" } }).J;
let k: import(\"l\", { with: { \"resolution-mode\": \"require\" } }).M;
let n: import(\"o\", // five
{ with: { \"resolution-mode\": \"require\" } }).P;
";

const TABS_IN_TEXT: &str =
    "foo(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", b);
foo(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", b);
foo(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", b);
foo(\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", b);
foo(`aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa	aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa`, b);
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

const BLOCK_COMMENTS_AROUND_A_UNION: &str = "export type A = /**
 * one
 */ | \"b\" /**
 * two
 */ | \"d\";
type B = /** three
*/ \"b\" | \"d\";
type C = /** four */ | \"b\" | /** five */ \"d\";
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

const COMMENTS_IN_PARENTHESES_BEHIND_AN_EQUALS_SIGN: &str = "var functions = ( // one
'a' + \"b\");
v = ( // two
max - min > 4 * timeUnits.month || // three
max - min < 4 * timeUnits.month || c);
w = (( // four
(0, a.b)(c, d) && e));
";

const COMMENTS_IN_FRONT_OF_THE_DOT: &str = "const s = a().b(c)
/**
 * one
 */ .e(100);
a().b(c) /* two */ .e(100);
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

const COMMENTS_BEFORE_A_LONE_SEMICOLON: &str = "a()
/* one */;
/** two */;
/** three */ b;
c
/* four */;

d;
class A { e = f
/* five */;
g }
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

const COMMENTS_BEHIND_A_NUMBER_IN_BRACKETS: &str = "this.aaaaaaaaaaaaaaaaaaaaaaaaaaaa[0 /* AAAAAAAAAAAAAAAAAAAA.Bbbbbbbbbbbbbbbbbbbbbbbb */] = false;
a[1 // two
].b.c(d).e();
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

const COMMENTS_BEHIND_A_HOLE: &str = "const [, // one
a, , b] = c;
const [ // two
, d] = c;
const [, /* three */ e] = c;
f = [ , , // four
g];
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

const EXPORTED_SIGNATURES: &str = "export declare function a(b: c): d /* é */ ;
export function e(b: c): d /* f
g */;
export function e(b) {}
export import h = i.j /* k */;
export default function l(b: c): d /* m */ /* n */;
export declare function o(b: c): d /* p */
q;
";

const SIGNATURE_PARAMETERS: &str = "declare function f( // é
  a: b, c: d
): number;
declare function f<T>( // c
a: T): number;
declare class A { f( // c
a: T): number; }
interface B { f( // c
a: T): number; ( /* c */ a: T): number; new ( // c
a: T): number }
type C = ( // c
a: T) => number;
type D = (/* c */ a: T) => number;
declare function e /* c */ (a: b): number;
declare function e<T> /* c */ ({ a }: T): number;
interface E { f? /* c */ (a: b): T; new /* c */ (a: T): number; f /* c */ (): T }
type F = new /* c */ (a: b) => c;
declare class G { f /* c */ (a: b): c }
function g( // c
  a: number): number;
function g(/* c */ a: number): number;
function g(a) { // c
}
";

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

const CLASSES_IN_ASSIGNMENTS: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaa.b = class Éaaaaaaaaaaaaaaaaaaaaaaaaaaa extends bbbbbbbbbbbbbbbb.c { a() {} };
aaaaaaaaaaaaaaaaaaaaaaaaaaa.b = class Aaaaaaaaaaaaaaaaaaaaaaaaaaaa extends bbbbbbbbbbbbbbbb.c {};
let aaaaaaaaaaaaaaaaaaaaa = (Aaaaaaaaaaaaaaa = class Aaaaaaaaaaaaaa extends Bbbbbbbbbbbbbbbbb { a() {} });
a = class A extends b.c { d() {} };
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

const COMMENTS_AROUND_PARAMETERS: &str = "function f() /* c */ {}
function f() // c
{}
function f(a) // c
{ b }
function f(a) /* c */ { b }
function f(a) // c
 : string { b }
function f(a) /* c */ : string { b }
function /* c */ f() {}
function f /* c */ () {}
function f // c
() {}
function f /* c */ (a) {}
function f // c
(a) {}
(function /* c */ () {});
(function () /* c */ {});
(function /* c */ (a) {});
(function (a) /* c */ {});
(function (a) // c
 {});
(function () // c
 {});
interface A { f(a) /* g */ : string; g(a) // d
 : string; new () /* e */ : string; () /* f */ : string }
class A { f(a) /* g */ : string; g(a) // d
 : string {} h(a) /* e */ {} i() // f
 {} j /* k */ () {} l /* m */ (a) {} }
x = { f(a) /* g */ : string {}, g(a) // d
 : string {}, h(a) /* e */ {}, i() // f
 {}, j /* k */ () {}, l /* m */ (a) {} }
declare function f(a) /* c */;
declare function f() /* c */ : string;
declare function f() // c
 : string;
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

const COMMENTS_IN_FOR_HEADS: &str = "for (/* a */; b; c) {}
for (; /* a */; c) {}
for (; b; /* a */) {}
for (a; /* b */; /* c */) {}
for (; b; (c) /* d */) {}
for (/* a */;;) {}
for (/* a */ let a = 1; /* b */ b; /* c */ c /* d */) {}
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

const TYPE_COMMENTS_OF_METHODS: &str =
    "class A { b /** @type {T} */ (a) {} c /** d */ (a) {} constructor /** e */ () {} }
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

const TYPE_COMMENTS_OF_LAST_ARGUMENTS: &str = "app.get(\"/\", /** @type {Handler} */
(req, res) => { a; });
foo(a /** @type {T} */, (b) => { c });
it(\"a\", /** @type {T} */
() => { b; });
it(\"a\", /** @type {T} */
function () { b; });
new Foo(a, /** @type {T} */
(b) => { c });
a.b(c).d(e, /** @type {T} */
(b) => { c }).f();
app.get(\"/\", /* a */
(req, res) => { a; });
";

const TYPE_CASTS_BEHIND_A_SPREAD: &str = "f(...await /** @type {any} */ (x).y);
a = [...typeof /** @type {any} */ (x), ...new /** @type {any} */ (y)(), ...b.await /* c */ (z)];
";

const TYPE_CASTS_THAT_START_WITH_PARENTHESES: &str = "a = /** @type {b} */ ((cccccccccccccccccccccccc && ddddddddddddddddddddddddddddddddd({}, eeeeeeeeeeeeeeee)) || {});
f(/** @type {b} */ ((cccccccccccccccccccccccc && ddddddddddddddddddddddddddddddddd({}, eeeeeeeeeeeeeeee)) || g));
a = /** @type {b} */ (/* c */ ((d) /* e */) /* f */ );
";

const SUPPRESSED_SIGNATURES: &str = "export // prettier-ignore
function h(a: b): c /* c */;
export default // prettier-ignore
function h(a: b): c /* c */;
export // prettier-ignore
import a = b.c /* c */;
";

const NESTED_EMPTY_BLOCKS: &str = "function f() {{}}
() => {{} a};
class A { b() {{}} static {{}} }
for (;;) {}
try {} catch {}
try {} catch {} finally {}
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

const TYPE_COMMENTS_IN_FRONT_OF_ARGUMENTS: &str = "x = f(a) /** @type {T} */ (b);
new (foo())/** @type {T} */(a);
f?./** @type {T} */(b);
f(a /** @type {T} */, (b) => {});
f(a /** @type {T} */, () => {});
x = new B /** @type {T} */ (c);
a.b().c(d) /** @type {T} */ (e);
";

const CHAINS_WITH_TYPE_CASTS: &str = "a.b(/** @type {A} */ (c)).d().e();
a.b(c).d(/** @type {A} */ (c)).e();
a.b(/** @type {A} */ (c)).d();
a.b(c).d().e();
a.b(/** c */ (c)).d().e();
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

const COMMENTS_BEHIND_A_RETURN_TYPE: &str = "function f(): A // c
{ a }
function f(): A // c
{}
function f(): A /* c */ // d
{}
function f(): A
// c
{}
function f(): A
// c
{ a }
function f(): A<B> // c
{}
function f(): A | B // c
{}
function f(): { a: b } // c
{}
class X { f(): A // c
{ a } }
class X { f(): A // c
{} }
class X { f(): A
// c
{} }
function f() /* c */ {}
function f(a) // c
{}
class A { m() // c
{} }
class A { m(): B // c
{} }
a = { m() // c
{} }
(function () // c
{});
(function (): A // c
{});
function f(): A /* c */
{}
function f(): A // c
 /* d */ { a }
function f(): A /* d */ // c
 {}
function f(): A // c
// d
 {}
function f(): A // c

// d
 {}
function f(): A
// c
// d
 {}
function f(): A // prettier-ignore
{ a }
(function (): A /* c */
{});
function f(): A /* c */ {}
function f(): A // c
{ /* d */ }
function f(): A // c
{ // d
}
function f(): A // c
{;}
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

const NESTED_TERNARIES_IN_ATTRIBUTES: &str = "x = <A b={a ? b : c ? d : () => { e; }} />;
x = <A>{a ? (b ? <B/> : c ? <C/> : <D><E/></D>) : null}</A>;
x = <A>{a ? b : c ? d : <D><E/></D>}</A>;
x = <A>{a ? <B><E/></B> : c ? (d ? <F/> : <D><E/></D>) : <D><E/></D>}</A>;
x = <A b={a ? b : c ? d : e} />;
x = <A b={a ? (c ? d : () => { e; }) : f} />;
x = <A b={a ? (c ? d : e ? f : () => { e; }) : f} />;
x = <A b={a ? b : () => { e; }} />;
x = <A b={[a ? b : c ? d : () => { e; }]} />;
x = <A>{[a ? b : c ? d : () => { e; }]}</A>;
";

const COMMENTS_BEHIND_THE_PARENTHESIS_OF_A_FUNCTION: &str = "function f( // c
a) {}
class A { f( // c
a) { b; } }
a = { f: function( // c
a) { b; } }
function f( /* c */
a) { b; }
function f(
// c
a) { b; }
declare function f( // c
a): void;
class A { f(a?: string/* c */ ); }
class A { f(a?: string/* c */ ): void; }
declare function f(a /* c */ );
declare function f(a /* c */ ): void;
function f() { return (b.c // c
) === \"d\"; }
class A { f(a): void // c
; }
function f(a// c
: B) {}
function f({ a }/* c */ : B) {}
function b( // one
  a, // two
  b,
) { c; }
function b( // one
  // two
  a,
) { c; }
function b( // one
  a // two
) { c; }
function b(
  a // two
) { c; }
function b( /* one */
  a, b
) { c; }
function b( // one
) { c; }
function b( // one
  a = () => { e; }, d
) { c; }
function b( // one
  aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, cccccccccccccccccccc
) { c; }
b(function( // one
  a
) { c; });
export default function ( // one
  a
) { c; }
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

const COMMENTS_IN_AN_IMPORT_ASSIGNMENT: &str = "import a = require /* c */ (\"b\");
import a = require( /* c */ \"b\");
import a = require( /* c */ \"b\") // d
;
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

const COMMENTS_IN_FRONT_OF_A_NULLABLE_TYPE: &str = "let a: (
// c
B | null)[];
type I = A<(
// c
B | null)[]>;
function f(a: (
// c
B | null)[], b) {}
type I = C & (
// c
B | null)[];
type I = A extends B ? (
// c
C<D> | null)[] : E;
type I = keyof (
// c
{ a: b } | null);
let a: ( // c
B | null)[];
let a: ( /* c */
B | null)[];
let a: ( /* c */ B | null)[];
let a: (
/* c */ B | null)[];
let a: (B | null
// c
)[];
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

const TYPE_COMMENTS_BETWEEN_SPECIFIERS: &str = "import { a, b, /** @type {T} */

c } from \"d\";
export { a, b, /** @type {T} */

c } from \"d\";
import { a, b, /* c */

c } from \"d\";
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

const PRIVATE_NAMES_IN_FRONT_OF_IN: &str = "const has = (obj) => #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj;
class A { #a; b(c) { return #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj; } }
class A { b(c) { x = #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj; } }
class A { b(c) { x = #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in c && #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj; } }
class A { b(c) { if (#aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj) {} } }
class A { b(c) { ffffffff(#aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj); } }
class A { b(c) { x = { a: #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj}; } }
class A { b(c) { x = !(#aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj); } }
class A { b(c) { x = #aaaa in objjjjjjjjjj in ccccccccccccccccccccccccc; } }
class A { b(c) { x = #aaaa in objjjjjjjjjj + cccccccc * d; } }
class A { b(c) { x = (#aaaa in objjjjjjjjjj) + cccccccc * d; } }
class A { b(c) { x = (#aaaa in objjjjjjjjjj) == cccccccc; } }
class A { b(c) { x = #aaaa in objjjjjjjjjj == cccccccc; } }
class A { b(c) { x = #aaaa // c
in objjjjjjjjjj; } }
class A { b(c) { x = #aaaa /* c */ in /* d */ objjjjjjjjjj; } }
class A { b(c) { x = #aaaa in // c
 objjjjjjjjjj; } }
class A { b(c) { x = #aaaa in\x20
 // c
 objjjjjjjjjj; } }
class A { b(c) { x = (#aaaa in b).c; for (var i = (#a in b); ;) {} } }
class A { b(c) { x = #aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa in objjjjjjjjjj ? 1111 : 2; } }
class A { b(c) { x = (#aaaa in objjjjjjjjjj) instanceof cccccccc; } }
class A { b(c) { return (#aaaa in objjjjjjjjjj && a) || #b in c || d; } }
class A { b(c) { return #aaaa in {b: 1}; return #aaaa in [ccccccccccccccccccccccccccccccccccccccccccccc, dddddddddddddddddddddd]; } }
class A { b(c) { x = #aaaa
 // d
in objjjjjjjjjj; } }
";

const COMMENTS_IN_FRONT_OF_THE_PARAMETERS_OF_A_METHOD_JS: &str = "class A { sum( // c
  // d
  first, second) { return first + second; } }
class A { sum(
  // c
  first, second) { return first + second; } }
class A { sum( /* c */
  first, second) { return first + second; } }
class A { sum( /* c */
  { first, second }) { return first + second; } }
class A { sum( // c
  first) {} }
class A { get sum( // c
  ) { a; } }
x = { get sum( // c
   ) { return first + second; } };
class A { sum /* c */
 (first, second) { return first + second; } }
class A { sum( /** d
 */
first, second) { return first + second; } }
class A { sum( /** @type {T} */
first, second) { return first + second; } }
class A { sum( // c
  aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb) { return first + second; } }
const x = function( // both must be numbers
  first, second) {
  return first + second;
}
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

const LINE_COMMENTS_IN_FRONT_OF_A_DEFAULT_VALUE: &str = "function f( // c1
a = b /* c2 */.c) { d; }
function f( // c1
/* c2 */ a = b.c) { d; }
function f( // c1
a, /* c2 */ b = c.d) { d; }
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

const IGNORED_TYPES_OF_PROPERTIES: &str = "interface A { a: // prettier-ignore
B }
";

const COMMENTS_IN_THE_BRACKETS_OF_AN_ARRAY_TYPE: &str = "type A = (B | C // c1
)[/* c2 */];
type A = B // c1
[/* c2
*/];
type A = (keyof B // c1
)[ /* c2
*/];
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

const COMMENTS_IN_FRONT_OF_THE_FIRST_PARAMETER: &str = "class A { a(/** @type {T} */
 b, // d
 c) {} }
class A { a(/** @type {Taaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa} */
 baaaaaaaaaaaaaaaaaaaaaaaaaaaa, caaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) {} }
x = { a(/** @satisfies {T} */
 b, // d
 c) {} };
class A { a(/** @type {T} */
 ...b) {} }
class A { a(/** @type {T} */
 b) {} }
class A { #a(// c
 b) {} }
class A { a(/** c */
 b) {} }
function f(/** @type {T} */
 b, c) {}
";

const COMMENTS_BEHIND_A_CHECK_FOR_A_PRIVATE_NAME: &str = "x = #a in b /* c */ in d;
x = #a in b /* c */ < d;
x = #a in b < // c
 d;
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

const COMMENTS_AROUND_FINALLY: &str = "try { a } catch (b) { c } /* 1 */
 finally // 2
 { d }
try { a } finally /* 2 */
 { d }
try { a } /* 1 */ finally // 2
 { d }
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

const ASSIGNMENTS_IN_AN_ARROW_BODY: &str = "subscribe(() => (theBufferOfTheWindowedOperator = theClosingSubscriberOfTheOperator = null));
subscribe(() => (theBufferOfTheOperator = theClosingSubscriberOfTheWindowedOperatorOfTheStream = null));
subscribe(() => (buffer = closing = null));
a = b = theClosingSubscriberOfTheWindowedOperatorOfTheStreamOfTheSource = theValue;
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

const COMMENTS_IN_FRONT_OF_A_FUNCTION_BODY: &str =
    "f(function (lineNumber, line, operation, patchContent) /*istanbul ignore start*/
{ return /*istanbul ignore end*/ line === patchContent });
f(function (a) /* c */
{ b });
f(function (a) /* c */ { b });
function f(a) /* c */
{ b }
f(function () /* c */
{ b });
x = function (a) /* c */
{ b };
class A { f(a) /* c */
{ b } }
function f(a /* b */) /* c */
{ b }
function f(a, ...b) /* c */ /* d */
{ b }
function f({ a, b }) /* c */
{ b }
function f(a = 1) /* c */
{ }
function f(a) /* c */ // d
{ b }
function f(a) /** @type {T} */
{ b }
({ f(a) /* c */
{ b }, get a() /* c */
{ b }, set a(b) /* c */
{ c } });
function f() /* c */
{ b }
class A { f() /* c */
{ b } }
x = { async *f() /* c */ // d
{ b } }
x = function f() /* c */
{ b }
export default function () /* c */
{ b }
function f() /** @type {T} */
{ b }
class A { #f() /* c */
{ b } static async f() /* c */ // d
{ b } get a() /* c */
{ b } constructor() /* c */ /* d */
{ b } }
";

const COMMENTS_IN_FRONT_OF_A_TYPED_FUNCTION_BODY: &str = "function f(a): T /* c */
{ b }
function f(this: A) /* c */
{ b }
function f<A>(a) /* c */
{ b }
class A { constructor(private a) /* c */
{ b } }
function f(this: A) /* c */
: T { b }
class A { f() /* c */
{ b } }
class A { f(this: A) /* c */
{ b } }
x = { f() /* c */
{ b }, get a() /* c */
{ b } }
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

const NEW_BEHIND_A_SHORT_KEY: &str = "x = { b: new B
// 1
(), c };
const a = new (b/* 7
 x */ )
// 4
();
a = new B /* c */
// 4
();
b = new B
/* c */
();
x = { bbbbbb: new B
// 1
(), c };
";

const TYPE_COMMENTS_IN_FRONT_OF_PARAMETERS: &str = "function f(/** @type {T} */ // the note
 a, b) {}
function f(/* 2 */ /** @type {T} */
 a, b) {}
function f(/** @type {T} */
 a, b) {}
function f(/* 1 */ // 2
 // 3
 a, b) {}
function f(/* 1 */
 /** @type {T} */
 a, b) {}
";

const ARROW_CHAINS_BEHIND_A_WIDE_NAME: &str = "const aWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideName = (...filters) => (update) => { a };
a.aWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideNameaWideName = (a) => (b) => c;
/** cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc */ const allOf = (...filters) => (update) => { a };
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

const LINE_COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_PROPERTY: &str = "class A { a // 1
= // 2
b.c(d); }
";

const COMMENTS_BEHIND_TYPE_PARAMETERS: &str = "class A { a<T>() /* c */
{ b } }
function a<T>() /* c */
{ b }
function a<T>(b) /* c */
{ b }
";

const JSX_IN_A_TYPE_CAST: &str = "f(b && /** @type {T} */ (<div aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa>looooooong</div>));
";

const ARROW_CHAINS_BEHIND_A_PARENTHESIS: &str = "f((a) => /**
 * e
 */ (c) => { a });
f((a) =>
/* c */
 (c) => (d) => { a });
f((error) => ({aaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb}) => (ccccccc) => { a });
f((error) => (aaa) => /* c */ ({aaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbb}) => (ccccccc) => { a });
";

const TYPE_COMMENTS_AMONG_OTHERS: &str = "function f(/**
 * @type {T}
 *//**
 * b
 */
a) {}
function f(/** @type {T} */ /* b */ // c
a) {}
function f(/** @type {T} */ // c
a) {}
function f(/* x */ /** @type {T} */ // c
a) {}
function f(// c
a) {}
";

const COMMENTS_BEHIND_THE_RETURN_TYPE_OF_A_METHOD: &str = "class A { f(): T /* c */
{ b } }
class A { f(): T /* c */ // d
{ b } }
class A { f(): T /* c */ { b } }
class A { f(a: B): T /* c */
{ b } }
class A { get f(): T | U /* c */
{ b } }
class A { f(): { a: b } /* c */
{ b } }
x = { f(): T /* c */
{ b } }
x = { get f(): T /* c */
{ } }
class A { f(): T /* c */
{ } }
class A { f(): T // c
{ } }
class A { f(): T /** @type {T} */
{ b } }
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

const IGNORED_SEQUENCES: &str = "x = /* prettier-ignore */ ((/* c2 */ b), c);
x = /* prettier-ignore */ ((b), c   +1);
f(/* prettier-ignore */ ((/* c2 */ b), c   +1));
x = /* c1 */ /* prettier-ignore */ ((/* c2 */ b), c   +1);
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

const CELLS_OF_JEST_TABLES: &str = "test.each`a
${<c
/* c1 */
>f</c>}`(\"b\", () => {});
test.each`a|b
${x + aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa + bbbbbbbbbbbbbbbbbbbbbbbbbbbbb}|${a // c
}
${a.b.c().d(() => 1).e(function() { return 1 }).f()}|${/* c */ b}
`(\"b\", () => {});
test.each`a
${[{a: 1, b: 2}, {c: 3, d: 4}]}
`(\"b\", () => { x = [{a: 1, b: 2}, {c: 3, d: 4}] });
test.each`a
${() => { b }}`(\"b\", () => {});
";

const TYPE_CASTS_IN_JSX_CONDITIONALS: &str = "x = a ? <b /> : /** @type {T} */ (c ? <d /> : <e />);
x = a ? /** @type {T} */ (c ? <d /> : <e />) : <b />;
x = a ? <b /> : c ? <d /> : /** @type {T} */ (e ? <f /> : <g />);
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

const IGNORED_RIGHT_SIDES_OF_A_LOOP: &str = "for (const a of // prettier-ignore
// prettier-ignore
 b) {}
for (a of // c1
/* c2 */
// prettier-ignore
 b) {}
for (a of // eslint-disable-line
  // prettier-ignore
  [1,2,   3]) {}
for (a of\x20
  // prettier-ignore
  [1,2,   3]) {}
for (const a /** a
 *//**
 * @type {T}
 */ of (c)) d;
for (a of /* prettier-ignore */ [1,2,   3]) {}
for (a /* prettier-ignore */ of [1,2,   3]) {}
for (a in // c
 /* prettier-ignore */ [1,2,   3]) {}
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

const CHAINS_IN_THE_CALLEE_OF_NEW: &str = "abc = new (b.c().d().e())
// 1
();
abc = new (wrapper.find().prop().aa().bb())
// 1
();
abc = new (a`
b`)
// 1
();
abc = new (b.c())
// 1
();
abc = new (b.c().d())
// 1
();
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

const NESTLED_COMMENTS_IN_FRONT_OF_BODIES: &str = "class A { f(): T /** a
 *//** @type {T}
 */
 { b } }
function f(a /* c */) /** a
 *//** @type {T}
 */
 { b }
";

const TYPE_COMMENTS_BEHIND_TYPED_VARIABLES: &str = "let a: B = /** @type {T} */ // c1
 [];
let a: B = /** @type {T} */ // c1
 { c };
let a: B = // c1
 [];
";

const TEMPLATES_IN_JEST_CELLS: &str = "test.each`a
${`x
${() => { b }}`}`(\"f\", () => {});
";

const IGNORE_COMMENTS_BEHIND_CALLEES_AND_IN_TEMPLATES: &str = "for (/** @type {T} */ (a.b
// prettier-ignore
) of c);
test.each`a
${`x
y` /* prettier-ignore */}`(\"f\", () => {});
new (/** @type {T} */ (a)
// prettier-ignore
);
z = `a
${`x
y` /* prettier-ignore */}`;
test.each`a
${b( `x
y`) /* prettier-ignore */}`(\"f\", () => {});
new (a  .b
// prettier-ignore
);
new (a  .b
// prettier-ignore
)();
new (a  .b /* prettier-ignore */);
new a  .b /* prettier-ignore */ ();
z = `a ${b  .c /* prettier-ignore */} ${ d  .e}`;
z = `a ${b  .c // prettier-ignore
} ${ d  .e}`;
z = `a ${a ? b  .c : d /* prettier-ignore */} ${ d  .e}`;
z = `a ${(a,   b  .c) /* prettier-ignore */} ${ d  .e}`;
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

const COMMENTS_BEHIND_PARAMETERS_IN_FRONT_OF_BODIES: &str = "function f(a
/* 1 */
) /* c */
{ b }
function f(a // 1
) /* c */ { b }
function f(a, // 1
) /* c */ { b }
function f(a, b
// 1
) /* c */ /* d */ { b }
class A { m(a
/* 1 */
) /* c */ { b } }
x = function (a // 1
) /* c */ { b }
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

const LINE_COMMENTS_BEHIND_DIRECTIVES: &str = "function f() // prettier-ignore
{ \"use strict\"; a  .b; c  .d }
function f() // c
{ \"use strict\"; a  .b }
function f() // c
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
function f() { // prettier-ignore
 'use strict'; }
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

const IGNORED_EXPRESSIONS_IN_TYPE_CASTS: &str = "for (/** @type {T} */ (a.b
// prettier-ignore
) of c);
x = /** @type {T} */ (a.b
// prettier-ignore
);
x = /** @type {T} */ (a  .b // prettier-ignore
);
x = /** @type {T} */ (a  .b /* prettier-ignore */);
x = /** @type {T} */ (/* prettier-ignore */ a  .b);
x = /** @type {T} */ (
/* prettier-ignore */ a  .b);
x = /** @type {T} */ (/* prettier-ignore */ a
  .b);
x = /** @type {T} */ (
/* prettier-ignore */
 a  .b);
x = /** @type {T} */ (// prettier-ignore
 a  .b);
x = /** @type {T} */ (
// prettier-ignore
 a  .b
);
x = /** @type {T} */ (a  .b
/* prettier-ignore */
);
x = /** @type {T} */ (a  .b
/* prettier-ignore */);
x = /** @type {T} */ (/* prettier-ignore */ [a,
 b]);
x = /** @type {T} */ ([a,
 b] /* prettier-ignore */);
x = /** @type {T} */ ([a,
 b] // prettier-ignore
);
x = /** @type {T} */ (a  .b) // prettier-ignore
;
f(/** @type {T} */ (a
  .b()
  .c()) // prettier-ignore
);
x = /** @type {T} */ (/* prettier-ignore */ a  .b /* c */);
x = /** @type {T} */ (/* prettier-ignore */ a  .b // c
);
x = /** @type {T} */ (/* prettier-ignore */ a  .b
// c
);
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

const SEQUENCES_BEHIND_EXPORT_DEFAULT: &str = "export default ((function ( ) {}  .a), b);
";

const COMMENTS_IN_UNIONS_OF_REST_ELEMENTS: &str = "type A = [...(B  | C // c
)];
type A = [...(B  | C /* c */)];
type A = [d: E, ...(B  | C // c
)];
";

const IGNORED_CODE_IN_PARENTHESES: &str = "export default /* prettier-ignore */ function  a() {}
(({ a:  b }  .c /* prettier-ignore */), d);
({ a:  b }  ?.c /* prettier-ignore */ .d).e;
((let  [a]) /* prettier-ignore */, b);
((function ( ) {}  .a /* prettier-ignore */), b);
for ((let  .a /* prettier-ignore */) in b);
x = () => (({ a:  b }  .c /* prettier-ignore */), d);
x = () => (({ a:  b }  .c /* prettier-ignore */) = d);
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

const LINES_OF_COMMENTS_IN_FRONT_OF_BODIES: &str = "interface A /* a */ // c
{ a:  b }
class A /* a */ // c
{ a  = b }
enum A /* a */ // c
{ a  = b }
namespace A /* a */ // c
{ a  .b }
declare module \"a\" /* a */ // c
{ let a: b; }
function f() /* a */ // c
{ a  .b }
function f() /* a */ /* d */
{ a  .b }
x = { f() /* a */ // c
{ a  .b } };
interface A /* a */
/* b */ { a:  b }
try /* a */ // c
{ a  .b } catch { c  .d } finally /* a */ // c
{ e  .f }
interface A /* prettier-ignore */ // c
{ a:  b }
class A /* prettier-ignore */ /* c */
{ a  = b }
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

const LINE_COMMENTS_IN_FRONT_OF_TEMPLATES: &str = "class A {
  private url: string = // the API
    `https://${host}/api`;
}
class A {
  url // the API
    = `https://${host}/api`;
}
function f(a = // c
 `a${ b  }`) {}
const { a = // c
 `a${ b  }` } = d;
enum A { a = // c
 `a${ b  }` }
x = { a: // c
 `a${ b  }` };
class A { a = // prettier-ignore
 `a${ b  }` }
function f(a = /* c */ `a${ b  }`) {}
function f(a = // c
 `a`) {}
function f(a = // c
 g(`a${ b  }`)) {}
let a = // c
 `a${ b  }`;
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
fn a_comment_in_front_of_the_type_parameters_of_a_class_prints() {
    assert_matches_prettier("a.ts", "class A /* é */ <T> {}\nclass B // é\n<T> {}\n");
}

#[test]
fn an_empty_line_around_a_separator_is_the_one_of_its_list() {
    assert_matches_prettier("a.js", COMMENTS_AROUND_SEPARATORS_BEHIND_A_BRACKET);
}

#[test]
fn a_chain_breaks_at_a_line_comment_behind_a_bracket() {
    assert_matches_prettier("a.js", LINE_COMMENTS_BEHIND_A_BRACKET);
}

#[test]
fn a_comment_stays_on_its_side_of_the_equals_sign_of_a_type() {
    assert_matches_prettier("a.ts", COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_TYPE);
}

#[test]
fn a_union_at_the_start_of_parentheses_has_no_space_in_front() {
    assert_matches_prettier("a.ts", CONDITIONAL_TYPES_THAT_START_WITH_A_UNION);
}

#[test]
fn experimental_ternaries_in_jsx_keep_their_empty_line() {
    assert_same(
        r#"{"endOfLine":"auto","experimentalTernaries":true}"#,
        "a.jsx",
        EXPERIMENTAL_TERNARIES_IN_JSX,
    );
}

#[test]
fn the_length_of_an_argument_is_its_number_of_characters() {
    assert_matches_prettier("a.js", ARGUMENTS_OF_WIDE_CHARACTERS);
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
fn many_member_chains_on_one_line_take_linear_time() {
    let text = format!("{}// d", "a.b(1).c(2);".repeat(20_000));
    let start = std::time::Instant::now();
    let output = format_stdin(
        Path::new(env!("CARGO_BIN_EXE_rasp")),
        &["fmt"],
        "{}",
        "chains.js",
        &text,
    );
    let mut expected = "a.b(1).c(2);\n".repeat(20_000);
    expected.insert_str(expected.len() - 1, " // d");
    assert_eq!(output, expected);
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
fn a_comment_beside_a_type_annotation_stays_there() {
    assert_matches_prettier("annotations.ts", COMMENTS_AROUND_TYPE_ANNOTATIONS);
}

#[test]
fn the_superclass_of_a_class_in_an_assignment_breaks_in_parentheses() {
    assert_matches_prettier("classes.js", CLASSES_IN_ASSIGNMENTS);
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
fn a_comment_beside_parameters_goes_where_prettier_puts_it() {
    assert_matches_prettier("parameters.ts", COMMENTS_AROUND_PARAMETERS);
}

#[test]
fn an_expression_in_a_type_cast_breaks_as_if_it_had_no_parent() {
    assert_matches_prettier("casts.jsx", BROKEN_TYPE_CASTS);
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
fn a_type_cast_on_the_left_of_an_assignment_stays_there() {
    let source = "if (a !== (/** @type {any} */ (b)[c] ??= d(b))) {\n}\n";
    assert_formats_to("assignments.js", source, source);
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
fn a_comment_in_front_of_a_union_is_indented_with_it() {
    assert_matches_prettier("union.ts", UNION_COMMENTS);
}

#[test]
fn a_comment_behind_a_heritage_keyword_goes_behind_the_name() {
    assert_matches_prettier("heritage.ts", HERITAGE_COMMENTS);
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
fn a_comment_in_front_of_the_only_type_argument_breaks_the_list() {
    assert_matches_prettier("arguments.ts", TYPE_ARGUMENTS);
}

#[test]
fn a_comment_at_the_end_of_an_exported_signature_goes_behind_the_semicolon() {
    assert_matches_prettier("exported.ts", EXPORTED_SIGNATURES);
}

#[test]
fn a_comment_behind_the_parenthesis_of_a_signature_stays_there() {
    assert_matches_prettier("signature.ts", SIGNATURE_PARAMETERS);
}

#[test]
fn a_comment_behind_a_comma_operator_does_not_break_the_assignment() {
    assert_matches_prettier("sequence.js", COMMENTS_BEHIND_A_COMMA_OPERATOR);
}

#[test]
fn a_comment_around_the_first_holes_leads_the_first_element() {
    assert_matches_prettier("holes.js", COMMENTS_BEHIND_A_HOLE);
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
fn a_comment_before_a_lone_semicolon_looks_at_the_text_behind_it() {
    assert_matches_prettier("lone.js", COMMENTS_BEFORE_A_LONE_SEMICOLON);
}

#[test]
fn a_comment_on_its_own_line_in_dropped_parentheses_stays_with_the_statement() {
    assert_matches_prettier("dropped.js", COMMENTS_IN_DROPPED_PARENTHESES);
}

#[test]
fn a_comment_in_front_of_the_semicolon_of_a_type_alias_stays_with_it() {
    assert_matches_prettier(
        "semicolons.ts",
        COMMENTS_IN_FRONT_OF_THE_SEMICOLON_OF_A_TYPE,
    );
}

#[test]
fn a_comment_behind_a_number_in_brackets_does_not_break_them() {
    assert_matches_prettier("brackets.js", COMMENTS_BEHIND_A_NUMBER_IN_BRACKETS);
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
fn a_comment_behind_a_separator_passes_those_in_front_of_it() {
    assert_matches_prettier("separators.js", COMMENTS_AROUND_A_SEPARATOR);
}

#[test]
fn a_comment_in_dropped_parentheses_behind_an_equals_sign_stays_on_its_line() {
    assert_matches_prettier("equals.js", COMMENTS_IN_PARENTHESES_BEHIND_AN_EQUALS_SIGN);
}

#[test]
fn a_comment_on_a_new_line_in_front_of_a_dot_stays_there() {
    assert_matches_prettier("dots.js", COMMENTS_IN_FRONT_OF_THE_DOT);
}

#[test]
fn a_comment_of_several_lines_leads_the_whole_union() {
    assert_matches_prettier("union.ts", BLOCK_COMMENTS_AROUND_A_UNION);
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
fn a_comment_behind_an_arrow_does_not_indent_the_body() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_AN_ARROW);
}

#[test]
fn a_comment_of_several_lines_behind_a_method_name_keeps_the_parameters_together() {
    assert_matches_prettier("a.js", BLOCK_COMMENTS_BEHIND_A_METHOD_NAME);
}

#[test]
fn a_comment_in_front_of_type_parameters_stays_there() {
    assert_matches_prettier("a.ts", COMMENTS_IN_FRONT_OF_TYPE_PARAMETERS);
}

#[test]
fn an_import_type_breaks_like_a_call() {
    assert_matches_prettier("a.ts", COMMENTS_IN_AN_IMPORT_TYPE);
}

#[test]
fn a_tab_in_a_string_has_no_width() {
    assert_matches_prettier("a.js", TABS_IN_TEXT);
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
fn a_comment_inside_a_type_cast_does_not_move_the_cast() {
    assert_matches_prettier("a.js", COMMENTS_IN_A_TYPE_CAST);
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
fn a_comment_in_the_parentheses_behind_a_computed_callee_stays_there() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_A_COMPUTED_CALLEE);
}

#[test]
fn a_computed_member_in_front_of_a_chain_stays_on_its_line() {
    assert_matches_prettier("a.js", COMPUTED_MEMBERS_IN_A_CHAIN);
}

#[test]
fn a_type_comment_in_front_of_the_parenthesis_of_a_word_is_no_cast() {
    assert_matches_prettier("a.js", TYPE_COMMENTS_IN_FRONT_OF_PARENTHESES);
}

#[test]
fn a_comment_behind_async_goes_into_the_parentheses() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_ASYNC);
}

#[test]
fn a_suppressed_catch_parameter_keeps_its_parentheses() {
    assert_matches_prettier("a.ts", SUPPRESSED_CATCH_PARAMETERS);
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
fn a_line_comment_in_a_tag_does_not_become_text() {
    for (source, tag) in [
        ("<a b=\n// c\n\"d\" />", "<a\n      b=\"d\" // c\n    />"),
        ("<a b // c\n=\"d\" />", "<a\n      b=\"d\" // c\n    />"),
        ("<a:// c\nb />", "<a:b // c\n    />"),
        ("<T. // c\nU />", "<T.U // c\n    />"),
    ] {
        assert_formats_to(
            "a.jsx",
            &format!("x = <p>{source}</p>;\n"),
            &format!("x = (\n  <p>\n    {tag}\n  </p>\n);\n"),
        );
    }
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
fn the_comments_of_an_empty_slot_in_a_for_head_print_where_prettier_puts_them() {
    assert_matches_prettier("a.js", COMMENTS_IN_FOR_HEADS);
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
fn the_type_comment_of_a_method_leads_its_parameter() {
    assert_matches_prettier("a.js", TYPE_COMMENTS_OF_METHODS);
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
fn the_type_comment_of_the_last_argument_stays_in_front_of_it() {
    assert_matches_prettier("a.js", TYPE_COMMENTS_OF_LAST_ARGUMENTS);
    assert_matches_prettier("a.ts", TYPE_COMMENTS_OF_LAST_ARGUMENTS);
}

#[test]
fn a_type_cast_behind_a_spread_and_a_keyword_keeps_its_parentheses() {
    assert_matches_prettier("a.js", TYPE_CASTS_BEHIND_A_SPREAD);
}

#[test]
fn an_operand_in_its_own_parentheses_is_no_type_cast() {
    assert_matches_prettier("a.js", TYPE_CASTS_THAT_START_WITH_PARENTHESES);
}

#[test]
fn a_suppressed_exported_signature_prints_its_comment_once() {
    assert_matches_prettier("a.ts", SUPPRESSED_SIGNATURES);
}

#[test]
fn an_empty_block_in_a_function_takes_two_lines() {
    assert_matches_prettier("a.js", NESTED_EMPTY_BLOCKS);
}

#[test]
fn a_line_comment_behind_the_type_parameters_of_a_signature_stays() {
    assert_matches_prettier("a.ts", LINE_COMMENTS_BEHIND_TYPE_PARAMETERS);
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
fn a_type_comment_in_front_of_arguments_is_no_cast() {
    assert_matches_prettier("a.js", TYPE_COMMENTS_IN_FRONT_OF_ARGUMENTS);
}

#[test]
fn a_chain_with_a_type_cast_in_its_arguments_breaks() {
    assert_matches_prettier("a.js", CHAINS_WITH_TYPE_CASTS);
}

#[test]
fn comments_in_the_parentheses_of_a_union_stay_in_them() {
    assert_matches_prettier("a.ts", COMMENTS_IN_THE_PARENTHESES_OF_A_UNION);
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
fn a_comment_behind_a_return_type_goes_into_the_body() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_A_RETURN_TYPE);
}

#[test]
fn a_comment_behind_jsx_stays_in_the_parentheses() {
    assert_matches_prettier("a.tsx", COMMENTS_BEHIND_JSX);
}

#[test]
fn experimental_ternaries_in_jsx_attributes_have_one_line_break_at_the_end() {
    for options in [
        r#"{"endOfLine":"auto","experimentalTernaries":true}"#,
        r#"{"endOfLine":"auto","experimentalTernaries":true,"printWidth":40}"#,
    ] {
        assert_same(options, "a.tsx", NESTED_TERNARIES_IN_ATTRIBUTES);
    }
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
fn a_comment_behind_the_parenthesis_of_a_function_goes_behind_its_name() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_THE_PARENTHESIS_OF_A_FUNCTION);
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
fn a_block_comment_in_an_import_assignment_does_not_break_the_line() {
    assert_matches_prettier("a.ts", COMMENTS_IN_AN_IMPORT_ASSIGNMENT);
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
fn a_line_comment_behind_the_parenthesis_goes_into_the_body() {
    assert_formats_to(
        "a.js",
        "function f( // a\n  b,\n) {\n  c;\n}\n",
        "function f(b) {\n  // a\n  c;\n}\n",
    );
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
fn comments_behind_the_parent_of_jsx_stay_out_of_its_parentheses() {
    assert_matches_prettier("a.tsx", COMMENTS_BEHIND_THE_PARENT_OF_JSX);
}

#[test]
fn comments_in_front_of_a_nullable_type_stay_out_of_its_parentheses() {
    assert_matches_prettier("a.ts", COMMENTS_IN_FRONT_OF_A_NULLABLE_TYPE);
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
fn a_block_comment_behind_a_line_comment_and_a_return_type_stays_behind_it() {
    assert_formats_to(
        "a.ts",
        "function f(): A // b\n/* c */ {}\n",
        "function f(): A {\n  // b\n  /* c */\n}\n",
    );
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
fn a_type_comment_between_specifiers_leads_the_next_one() {
    assert_matches_prettier("a.js", TYPE_COMMENTS_BETWEEN_SPECIFIERS);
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
fn a_check_for_a_private_name_breaks_like_any_other_operation() {
    assert_matches_prettier("a.js", PRIVATE_NAMES_IN_FRONT_OF_IN);
}

#[test]
fn a_comment_in_front_of_the_parameters_of_a_method_goes_behind_its_name() {
    assert_matches_prettier("a.js", COMMENTS_IN_FRONT_OF_THE_PARAMETERS_OF_A_METHOD_JS);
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
fn a_comment_in_an_optional_chain_leads_the_value_of_a_property() {
    assert_matches_prettier("a.js", COMMENTS_IN_AN_OPTIONAL_CHAIN_OF_A_PROPERTY);
}

#[test]
fn a_line_comment_breaks_the_parameters_with_a_block_comment_behind_it() {
    assert_matches_prettier("a.js", LINE_COMMENTS_IN_FRONT_OF_A_DEFAULT_VALUE);
}

#[test]
fn a_block_comment_moves_with_the_line_comment_behind_it() {
    assert_matches_prettier("a.js", BLOCK_COMMENTS_IN_FRONT_OF_A_LINE_COMMENT);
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
fn a_comment_that_ignores_the_type_of_a_property_stays() {
    assert_matches_prettier("a.ts", IGNORED_TYPES_OF_PROPERTIES);
}

#[test]
fn comments_in_the_brackets_of_an_array_type_keep_their_lines() {
    assert_matches_prettier("a.ts", COMMENTS_IN_THE_BRACKETS_OF_AN_ARRAY_TYPE);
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
fn a_block_comment_behind_a_comma_goes_below_the_line_comment_in_front_of_it() {
    assert_matches_prettier("a.js", BLOCK_COMMENTS_BEHIND_A_COMMA);
}

#[test]
fn comments_on_both_sides_of_an_equals_sign_stay_there() {
    assert_matches_prettier("a.js", COMMENTS_ON_BOTH_SIDES_OF_AN_EQUALS_SIGN);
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
fn a_comment_in_front_of_the_first_parameter_stays_where_prettier_keeps_it() {
    assert_matches_prettier("a.js", COMMENTS_IN_FRONT_OF_THE_FIRST_PARAMETER);
}

#[test]
fn a_comment_behind_a_check_for_a_private_name_stays_in_front_of_the_operator() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_A_CHECK_FOR_A_PRIVATE_NAME);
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
fn comments_around_finally_go_into_its_block() {
    assert_matches_prettier("a.js", COMMENTS_AROUND_FINALLY);
}

#[test]
fn comments_in_a_nullable_type_stay_in_its_parentheses() {
    assert_matches_prettier("a.ts", COMMENTS_IN_A_NULLABLE_TYPE);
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
fn two_assignments_in_an_arrow_body_break_together() {
    assert_matches_prettier("a.js", ASSIGNMENTS_IN_AN_ARROW_BODY);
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
fn a_block_comment_in_front_of_a_function_body_trails_the_parameters() {
    assert_matches_prettier("a.js", COMMENTS_IN_FRONT_OF_A_FUNCTION_BODY);
}

#[test]
fn a_block_comment_in_front_of_a_typed_function_body_trails_the_parameters() {
    assert_matches_prettier("a.ts", COMMENTS_IN_FRONT_OF_A_TYPED_FUNCTION_BODY);
}

#[test]
fn comments_around_the_equals_sign_of_a_property_stay_together() {
    assert_matches_prettier("a.js", COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_PROPERTY);
}

#[test]
fn new_behind_a_short_key_stays_on_its_line() {
    assert_matches_prettier("a.js", NEW_BEHIND_A_SHORT_KEY);
}

#[test]
fn only_a_type_comment_that_ends_its_line_stays_in_the_parameters() {
    assert_matches_prettier("a.js", TYPE_COMMENTS_IN_FRONT_OF_PARAMETERS);
}

#[test]
fn an_arrow_chain_behind_a_wide_name_leaves_an_empty_line() {
    assert_matches_prettier("a.js", ARROW_CHAINS_BEHIND_A_WIDE_NAME);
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
fn nestled_comments_are_one_type_comment() {
    assert_matches_prettier("a.js", NESTLED_TYPE_COMMENTS);
}

#[test]
fn an_arrow_chain_with_a_comment_breaks_out_of_the_parentheses() {
    assert_matches_prettier("a.js", ARROW_CHAINS_WITH_COMMENTS_AS_ARGUMENTS);
}

#[test]
fn a_comment_behind_the_colon_of_a_return_type_stays_there() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_THE_COLON_OF_A_RETURN_TYPE);
}

#[test]
fn line_comments_around_the_equals_sign_of_a_property_break_behind_it() {
    assert_matches_prettier("a.js", LINE_COMMENTS_AROUND_THE_EQUALS_SIGN_OF_A_PROPERTY);
}

#[test]
fn a_comment_in_front_of_a_function_body_goes_behind_the_type_parameters() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_TYPE_PARAMETERS);
}

#[test]
fn jsx_in_a_type_cast_behind_a_logical_operator_is_indented() {
    assert_matches_prettier("a.jsx", JSX_IN_A_TYPE_CAST);
}

#[test]
fn an_arrow_chain_behind_a_parenthesis_is_not_indented() {
    assert_matches_prettier("a.js", ARROW_CHAINS_BEHIND_A_PARENTHESIS);
}

#[test]
fn a_type_comment_among_others_stays_with_the_first_parameter() {
    assert_matches_prettier("a.js", TYPE_COMMENTS_AMONG_OTHERS);
}

#[test]
fn a_comment_behind_the_return_type_of_a_method_stays_on_its_line() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_THE_RETURN_TYPE_OF_A_METHOD);
}

#[test]
fn an_ignored_left_side_of_a_loop_stays_as_it_is() {
    assert_matches_prettier("a.js", IGNORED_LEFT_SIDES_OF_A_LOOP);
}

#[test]
fn the_comments_in_an_ignored_sequence_print_once() {
    assert_matches_prettier("a.js", IGNORED_SEQUENCES);
}

#[test]
fn new_without_arguments_takes_no_comment_behind_it() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_NEW_WITHOUT_ARGUMENTS);
}

#[test]
fn the_cells_of_a_jest_table_keep_their_line_breaks() {
    assert_matches_prettier("a.jsx", CELLS_OF_JEST_TABLES);
}

#[test]
fn a_jest_table_keeps_the_line_breaks_of_crlf_files() {
    for options in [r#"{"endOfLine":"crlf"}"#, r#"{"endOfLine":"auto"}"#] {
        for text in [
            "test.each`a\r\n${`x\r\ny`}`(\"b\", () => {});\r\n",
            "test.each`a | b\r\n${() => { b }} | ${1}`(\"b\", () => {});\r\n",
        ] {
            assert_same(options, "a.js", text);
        }
    }
}

#[test]
fn a_type_cast_in_a_jsx_conditional_keeps_its_parentheses() {
    assert_matches_prettier("a.jsx", TYPE_CASTS_IN_JSX_CONDITIONALS);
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
fn nestled_comments_in_front_of_parameters_stay_together() {
    assert_matches_prettier("a.js", NESTLED_COMMENTS_IN_FRONT_OF_PARAMETERS);
}

#[test]
fn an_ignored_right_side_of_a_loop_stays_as_it_is() {
    assert_matches_prettier("a.js", IGNORED_RIGHT_SIDES_OF_A_LOOP);
}

#[test]
fn the_brackets_of_new_break_in_front_of_a_comment() {
    assert_matches_prettier("a.ts", BRACKETS_OF_NEW);
}

#[test]
fn a_type_comment_behind_an_equals_sign_is_no_type_cast() {
    assert_matches_prettier("a.ts", TYPE_COMMENTS_BEHIND_AN_EQUALS_SIGN);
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
fn a_script_with_a_byte_order_mark_can_start_with_a_hashbang() {
    let options = r#"{"endOfLine":"auto"}"#;
    for text in [
        "\u{feff}#!/usr/bin/env node\na  = 1\n",
        "\u{feff}foo(aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb)\n",
        "\u{feff}\n\n",
        "\u{feff}",
    ] {
        assert_same(options, "a.js", text);
    }
}

#[test]
fn an_ignored_left_side_of_a_loop_keeps_its_parentheses() {
    assert_matches_prettier("a.js", IGNORED_LEFT_SIDES_IN_PARENTHESES);
}

#[test]
fn a_chain_in_the_callee_of_new_breaks_on_the_line_of_the_equals_sign() {
    assert_matches_prettier("a.js", CHAINS_IN_THE_CALLEE_OF_NEW);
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
fn an_ignored_expression_on_several_lines_does_not_break_what_is_around_it() {
    assert_matches_prettier("a.js", IGNORED_EXPRESSIONS_ON_SEVERAL_LINES);
}

#[test]
fn jsx_in_a_type_cast_makes_no_jsx_conditional() {
    assert_matches_prettier("a.jsx", JSX_IN_TYPE_CASTS);
}

#[test]
fn nestled_comments_in_front_of_a_function_body_stay_together() {
    assert_matches_prettier("a.ts", NESTLED_COMMENTS_IN_FRONT_OF_BODIES);
}

#[test]
fn a_type_comment_behind_a_typed_variable_breaks_behind_the_equals_sign() {
    assert_matches_prettier("a.ts", TYPE_COMMENTS_BEHIND_TYPED_VARIABLES);
}

#[test]
fn templates_in_the_cells_of_a_jest_table_are_indented() {
    assert_matches_prettier("a.js", TEMPLATES_IN_JEST_CELLS);
}

#[test]
fn an_ignore_comment_behind_a_callee_or_in_a_template_is_obeyed() {
    assert_matches_prettier("a.js", IGNORE_COMMENTS_BEHIND_CALLEES_AND_IN_TEMPLATES);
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
fn comments_in_front_of_a_body_follow_the_ones_that_end_the_parameters() {
    assert_matches_prettier("a.ts", COMMENTS_BEHIND_PARAMETERS_IN_FRONT_OF_BODIES);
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
fn an_ignore_comment_in_front_of_a_body_ignores_its_first_statement() {
    assert_matches_prettier("a.ts", IGNORE_COMMENTS_IN_FRONT_OF_BODIES);
}

#[test]
fn a_line_comment_in_front_of_a_body_stays_in_front_of_typescript_directives() {
    assert_matches_prettier("a.ts", LINE_COMMENTS_IN_FRONT_OF_DIRECTIVES);
}

#[test]
fn a_line_comment_in_front_of_a_body_goes_behind_javascript_directives() {
    assert_matches_prettier("a.js", LINE_COMMENTS_BEHIND_DIRECTIVES);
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
fn an_ignore_comment_in_front_of_an_experimental_ternary_is_obeyed() {
    let options = r#"{"endOfLine":"auto","experimentalTernaries":true}"#;
    let text = "x = /* prettier-ignore */ a?b:   c;\nlet y = /* prettier-ignore */ a?b:\n  c;\nx = { a: /* prettier-ignore */ a?b:   c };\nx = /* c */ a?b:   c;\n";
    assert_same(options, "a.js", text);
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
fn an_ignored_expression_is_indented_in_its_type_cast() {
    assert_matches_prettier("a.js", IGNORED_EXPRESSIONS_IN_TYPE_CASTS);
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
fn a_comment_behind_a_union_type_stays_on_its_line() {
    assert_formats_to(
        "a.ts",
        "type A // c\n= B | C; // d\nlet x;\n",
        "type A =\n  // c\n  B | C; // d\nlet x;\n",
    );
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
fn several_expressions_behind_export_default_have_one_pair_of_parentheses() {
    assert_matches_prettier("a.js", SEQUENCES_BEHIND_EXPORT_DEFAULT);
}

#[test]
fn a_comment_behind_the_last_member_of_the_union_of_a_rest_element_does_not_break_it() {
    assert_matches_prettier("a.ts", COMMENTS_IN_UNIONS_OF_REST_ELEMENTS);
}

#[test]
fn ignored_code_in_other_parentheses_needs_none_of_its_own() {
    assert_matches_prettier("a.js", IGNORED_CODE_IN_PARENTHESES);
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
fn an_ignored_class_field_keeps_its_brackets_and_its_question_mark() {
    assert_matches_prettier("a.ts", IGNORED_CLASS_FIELDS);
}

#[test]
fn let_in_front_of_as_keeps_its_parentheses_in_the_head_of_a_loop() {
    for text in ["for ((let) as B;;);\n", "for ((let as B);;);\n"] {
        assert_formats_to("a.ts", text, "for ((let) as B; ;);\n");
    }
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
fn all_comments_of_the_line_in_front_of_a_body_go_into_it() {
    assert_matches_prettier("a.ts", LINES_OF_COMMENTS_IN_FRONT_OF_BODIES);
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
fn a_comment_in_front_of_a_non_null_mark_does_not_break_the_line() {
    assert_matches_prettier("a.ts", COMMENTS_IN_FRONT_OF_NON_NULL_MARKS);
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
fn a_line_comment_stays_in_front_of_a_template() {
    assert_matches_prettier("a.ts", LINE_COMMENTS_IN_FRONT_OF_TEMPLATES);
}

#[test]
fn an_ignore_comment_that_ends_the_line_of_a_field_does_not_ignore_its_value() {
    assert_matches_prettier("a.ts", BLOCK_COMMENTS_BEHIND_THE_EQUALS_SIGN_OF_A_FIELD);
}

#[test]
fn an_ignore_comment_on_its_own_line_ignores_the_whole_default_value() {
    assert_matches_prettier("a.ts", IGNORED_DEFAULT_VALUES);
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
fn comments_behind_the_last_specifier_stay_with_it_or_lead_the_source() {
    assert_matches_prettier("a.js", COMMENTS_BEHIND_THE_LAST_SPECIFIER);
}

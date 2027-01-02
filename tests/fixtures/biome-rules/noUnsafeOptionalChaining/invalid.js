(obj?.foo)();
(obj.foo ?? bar?.baz)();
(obj.foo || bar?.baz)();
(obj?.foo && bar)();
(bar && obj?.foo)();
(obj?.foo?.())();
(obj?.foo).bar;
(obj?.foo)[1];
(obj?.foo)`template`
new (obj?.foo)();
new (obj?.foo?.())()
new (obj?.foo?.() || obj?.bar)()
async function wait1() { (await obj?.foo)(); }
async function wait2() { (await obj?.foo).bar; }
async function wait3() { (bar?.baz ?? await obj?.foo)(); }
async function wait4() { (bar && await obj?.foo)(); }
async function wait5() { (await (bar && obj?.foo))(); }

// spread
[...obj?.foo];
bar(...obj?.foo);
new Bar(...obj?.foo);

// destructuring
{ const {foo} = obj?.bar; }
{ const {foo} = obj?.bar(); }
{ const {foo: bar} = obj?.bar(); }
{ const [foo] = obj?.bar; }
{ const [foo] = obj?.bar || obj?.foo; }
([foo] = obj?.bar);
{ const [foo] = obj?.bar?.(); }
[{ foo } = obj?.bar] = [];
({bar: [ foo ] = obj?.prop} = {});
[[ foo ] = obj?.bar] = [];
async function wait6() { const {foo} = await obj?.bar; }
async function wait7() { const {foo} = await obj?.bar(); }
async function wait8() { const [foo] = await obj?.bar || await obj?.foo; }
async function wait9() { ([foo] = await obj?.bar); }

// class declaration
class A extends obj?.foo {}
async function wait10() { class A extends (await obj?.foo) {}}

// class expression
var a = class A extends obj?.foo {}
async function wait11() { var a = class A extends (await obj?.foo) {}}

// relational operations
foo instanceof obj?.prop
async function wait12() { foo instanceof await obj?.prop }
1 in foo?.bar;
async function wait13() { 1 in await foo?.bar; }

// for...of
for (foo of obj?.bar);
async function wait14() { for (foo of await obj?.bar);}

// sequence expression
(foo, obj?.foo)();
(foo, obj?.foo)[1];
async function wait15() { (await (foo,  obj?.foo))(); }
async function wait16() { ((foo, await obj?.foo))(); }
async function wait17() { (foo, await obj?.foo)[1]; }
async function wait18() { (await (foo, obj?.foo)) [1]; }

// conditional expression
(a ? obj?.foo : b)();
(a ? b : obj?.foo)();
(a ? obj?.foo : b)[1];
(a ? b : obj?.foo).bar;
async function wait19() { (await (a ? obj?.foo : b))(); }
async function wait20() { (a ? await obj?.foo : b)(); }
async function wait21() { (await (a ? b : obj?.foo))(); }
async function wait22() { (await (a ? obj?.foo : b))[1]; }
async function wait23() { (await (a ? b : obj?.foo)).bar; }
async function wait24() { (a ? b : await obj?.foo).bar; }

(obj?.foo && obj?.baz).bar

(foo ? obj?.foo : obj?.bar).bar

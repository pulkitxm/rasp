


(foo.bar ?? {})[baz];
























//this expression
(this || {}).bar;
(this || ({})).bar;
(await this || {}).bar;
const foo = (this || {}).baz;

((this || {}).foo2 || {}).foo3;

if (foo) { (this || {}).bar; }
if ((this || {}).bar) { foo.bar; }

(undefined && this || {}).bar;
(this ?? {}).bar;
(this ?? ({})).bar;
(await this ?? {}).bar;

const fou = (this ?? {}).baz;
((this ?? {}).foo2 ?? {}).foo3;

if (foo) { (this ?? {}).bar; }
if ((this ?? {}).bar) { foo.bar; }


(((typeof this) as string) || {}).bar;

// this expression with private name























// (new foo || {}).bar;  // tracked here https://github.com/rome/tools/issues/3257
(foo() || {}).bar;
((foo || {}).bar() || {}).baz;
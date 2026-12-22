library;

class A {
  final List<int> values;
  const A([this.values = const []]);
  const A.named({this.values = const <int>[]});
  A.empty() : values = [] {}
  A.commented() : values = [] {
    // nothing
  }
  A.factory(int a) : values = [];
  factory A.other() {}
  void set value(int v) {}
  int get value => 1;
}

@deprecated
void old() {}
@Deprecated('use other')
@deprecated
void older() {}

const a = const A();
const b = [const A(), const A.named(values: const [])];
final c = const A(const [1]);
final d = const [const A(), const [1], const {1: const [1]}];
final e = [const A(), A(const [])];
@A(const [1])
void f([A x = const A()]) {
  new A();
  new A.named();
  const g = const (1, const A());
  var h = const (1, 2);
  switch (x) {
    case const A():
      break;
    case const A.named():
  }
  '${const A()}';
}

var x;
var y, z = 1;
int? n1 = null;
int? n2 = null, n3;
final int? n4 = null;
late int? n5 = null;
dynamic n6 = null;
var n7 = null;
void Function()? n8 = null;
(int, int)? n9 = null;

void variables(callback(int a), void b(), [int c() = null, int? d = null]) {
  var a;
  int? e = null;
  late int g = 1;
  for (var i, j = 0;;) {}
}

void strings(String s, dynamic m, int? n, Object o) {
  '${s}';
  '${s} ${s}x ${s}_ ${s}1 ${s}\$ ${s.length} ${m}';
  '${this}';
  r'${s}';
  'a' + 'b';
  'a' + s;
  'a' 'b' + 'c';
  '$s' + 'b' + 'c';
  'a\"b \' \c \d \e \n \$ \\ \u{1} \x41';
  "a\'b \" \a";
  '''a\'b \' \'''';
  """
a\"b""";
  '$s\-${s}\-';
  s = m == null ? s : m;
  s = m != null ? m : s;
  s = null == m ? s : m;
  s = m == null ? m : s;
  s = m.a != null ? m.a : s;
  s = (m != null) ? m : s;
  !(o is String);
  !(o is! String);
  !((o is String));
  !o.isEven;
  o..toString();
  o
    ..toString()
    ..hashCode;
  var t = o..toString();
  (o..toString());
  n ?? null;
}

class Functions extends Base {
  void Function() field;
  Functions(this.field(), int super.other(int a), {void named()?});
  Functions.empty(int /**/ a);
}

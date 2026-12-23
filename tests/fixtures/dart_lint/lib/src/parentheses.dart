class P {
  P(this.a) : b = (a == 1), c = (() => 1);
  P.named(bool x) : a = (x ? 1 : 2), b = x || (x && x), c = null;
  final int a;
  final bool b;
  final int Function()? c;
}

bool f(List<int> list, bool x, int y, String? s) {
  if ((x)) return (x);
  while ((x)) {}
  print((1));
  print((x && x));
  print('${(y)}');
  var a = (y);
  var b = (y == 1);
  a = (y + 1);
  var c = -(1 + 2);
  var d = (1 + 2).toString();
  var e = (list as Iterable<int>).length;
  var g = (x ? 1 : 2);
  var h = (await_(y));
  var i = ((y));
  var j = (int).toString();
  var k = (y).hashCode;
  var l = [(1), (y + 1), ...(list)];
  var m = {(1): (2)};
  var n = !(list.isEmpty);
  (() => 1)();
  ({1, 2}).length;
  (switch (y) { _ => 1 });
  list
    ..add((1))
    ..add((1 + 2));
  return (x && !x);
}

int await_(int x) => (x + 1);
var first = '日本 😀', after = (2);

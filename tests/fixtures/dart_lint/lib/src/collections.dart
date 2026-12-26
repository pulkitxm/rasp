add(List<int> b) {
  [1]..addAll(b);
  [1]
    ..addAll(b)
    ..addAll(b);
  [1]..add(1);
  [1]..addAll([1]);
  <int>[]..add(1);
  ({1})..add(1);
  ([1])..add(1);
  [1]
    ..length
    ..add(1);
  [1]..add(1).toString();
  [1].add(2);
  b..add(1);
  Map.fromIterable([1], key: (x) => x, value: (x) => x);
  new Map.fromIterable([1], value: (x) => x, key: (x) => x);
  Map<int, int>.fromIterable(
    [1],
    key: (x) => x,
    value: (x) {
      return x;
    },
  );
  new Map<int, int>.fromIterable([1], key: (x) => x, value: ((x) => x));
  Map.fromIterable([1], key: (x) => x);
  Map.fromIterable([1], key: ([x]) => x, value: (x) => x);
  Map.fromIterable([1], key: add, value: (x) => x);
  Map.fromIterable(
    [1],
    key: (x) => x,
    value: (x) {
      print(1);
      return x;
    },
  );
}

var a = () {};
final b = () {};
void Function() c = () {};
late final d = () {};

class A {
  var a = () {};
  final b = () {};
  static final c = () {};
  void m() {
    var a = () {};
    final b = () {};
    void Function() c = () {};
    var d = <T>(T x) => x;
    var e = (() {});
    var f = () {}, g = 1, h = () {};
    var i = () {};
    i = () {};
    var j = () {};
    void k() {
      j = () {};
    }

    for (var l = () {}; ;) {}
    var n = () {};
    {
      var n = () {};
      n = () {};
    }
    var o = () {};
    (o, _) = (() {}, 1);
    var p = () {};
    for (p in [() {}]) {}
    var q = () {};
    q ??= () {};
  }
}

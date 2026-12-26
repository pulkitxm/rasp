class A {
  final int x;
  late int l;
  int k = 1;
  final int _q;
  final Object? o;
  final Object o2;
  int w;
  static int s = 1;
  A(this.x, int l, int k, int _q, o, dynamic o2, int w)
    : _q = _q,
      o = o,
      o2 = o2,
      w = w {
    this.l = l;
    this.k = k;
  }
  A.used(int x, {required int q}) : x = x, _q = q, o = 1, o2 = 1, w = x;
  A.changed(int x, {required int q}) : _q = q, o = 1, o2 = q, w = 1, x = x {
    x = 1;
  }
  A.nested([int x = 1, int q = 1]) : _q = q, o = 1, o2 = 1, w = 1, x = x {
    {
      this.k = k;
    }
  }
  A.closure(int x, int w, {required int l, int s = 1})
    : _q = 1,
      o = 1,
      o2 = 1,
      w = w,
      x = x,
      super() {
    A.s = s;
    this.l = l + 1;
    print(() => w);
  }
  factory A.make(int a) {
    return A.nested(a);
  }
}

class B<T> {
  final T? t;
  final List<T> l;
  void Function()? cb;
  B(T t, List<T> l, void cb()) : t = t, l = l, cb = cb;
  B.untyped(t, l) : t = t, l = l;
}

enum E {
  a(1);

  final int x;
  const E(int x) : x = x;
}

extension type T(int a) {
  T.x(int a) : a = a;
}

class Primary(int a, int b) {
  final int a;
  int b = b;
  this : a = a;
}

class PrimaryBody(int a) {
  int a;
  this {
    this.a = a;
  }
}

class Typed {
  int a;
  int? b;
  final c;
  List<int> d;
  void Function() e;
  var f = 1;
  Typed(
    int this.a,
    int? this.b,
    dynamic this.c,
    List<int> this.d,
    void Function() this.e,
    int this.f,
  );
  Typed.other(int this.a, int this.b, int this.c, List<int> this.d, this.e);
}

class Sub extends Typed {
  Sub(
    int super.a,
    int? super.b,
    super.c,
    List<int> super.d,
    void Function() super.e,
    int super.f,
  );
}

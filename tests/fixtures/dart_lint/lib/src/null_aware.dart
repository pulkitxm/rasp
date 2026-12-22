int? top;

class A {
  int? f;
  final int? _p;
  List<int>? items;
  static int? s;
  A(this._p);
  int? get h => 1;
  void m(int? a, A? other, List<int>? list) {
    [if (a != null) a];
    [if (a != null) a!];
    [if (null != a) a];
    [if ((a) != null) a];
    [if (a != null) (a)];
    [if (f != null) f];
    [if (f != null) f!];
    [if (_p != null) _p];
    [if (_p != null) _p!];
    [if (s != null) s!];
    [if (A.s != null) s!];
    [if (h != null) h!];
    [if (top != null) top!];
    [if (this.f != null) f!];
    [if (this.f != null) this.f!];
    [if (a != null) a else 1];
    [if (a == null) a];
    [if (a != null && f != null) a];
    [if (a case var x?) x];
    [if (a case int x?) x];
    [if (a case var x) x];
    [if (a case var x? when x > 1) x];
    [if (a case (var x?)) x];
    [if (other?.h case final x?) x];
    [if (list != null) ...list];
    [if (list != null) ...?list];
    [if (items != null) ...items!];
    [if (list case var x?) ...x];
    ({if (a != null) a: 1});
    ({if (a != null) 1: a});
    ({if (a != null) 1: a!});
    ({if (f != null) f!: 1});
    ({if (f != null) 1: f!});
    ({if (a != null) a.abs(): a});
    ({if (a != null) ?a: a});
    ({if (a != null) 1: ?a});
    ({if (a case var x?) 1: x});
    ({if (a != null) a});
    [
      if (a != null)
        if (f != null) f!,
    ];
  }
}

class G<T> {
  T? a;
  List<T>? b;
  int? c;
  void m(T? d) {
    [if (a != null) a!];
    [if (b != null) b!];
    [if (c != null) c!];
    [if (d != null) d];
  }
}

class H<T> extends G<T> {
  void n() {
    [if (c != null) c!];
  }
}

class I extends G<int> {
  void n() {
    [if (a != null) a!];
    [if (c != null) c!];
  }
}

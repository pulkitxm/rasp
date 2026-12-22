class A {
  operator ==(o) => true;
}

class B {
  int get hashCode => 1;
}

class C {
  int hashCode = 1;
}

class D {
  bool operator ==(o) => true;
  int get hashCode => 1;
}

mixin E {
  bool operator ==(o) => true;
}

class F {
  int _a = 1;
  int get a => _a;
  set a(int x) => _a = x;
  int _b = 1;
  int get b {
    return _b;
  }

  set b(int x) {
    _b = x;
  }

  int _c = 1;
  int get c => _c;
  set c(num x) => _c = x as int;
  int _d = 1;
  int get d => _d;
  set d(x) => _d = x;
  int _e = 1;
  @deprecated
  int get e => _e;
  set e(int x) => _e = x;
  int _g = 1;
  int get g => _g;
  set g(int x) {
    _g = x;
    print(x);
  }

  int _h = 1;
  int get h => this._h;
  set h(int x) => this._h = x;
  int j = 1;
  int get i => j;
  set i(int x) => j = x;
  static int _l = 1;
  static int get l => _l;
  static set l(int x) => _l = x;
  int? _p = 1;
  int? get p => _p;
  set p(int x) => _p = x;
  var _w = 1;
  int get w => _w;
  set w(int x) => _w = x;
  int _v = 1;
  int get v => _v;
  set v(int _) => _v = _;
  dynamic _u;
  get u => _u;
  set u(x) => _u = x;
}

int get t => t;
int get t2 {
  return t2;
}

class G {
  int get a => a;
  int get b => this.b;
  int get c => 1 + c;
  int get d => G().d;
  int get e {
    var e = 1;
    return e;
  }

  int get f => f.isEven ? 1 : 2;
  int get g => g.abs();
  int get h => h!;
  int get i => this.i.abs();
  Function get j =>
      () => j;
  int get k {
    k = 1;
    this.k = 1;
    return 1;
  }

  set k(int x) {}
  int get l => call(l: l);
  int call({int? l}) => 1;
  int get m {
    m;
    return m + m;
  }

  static int get n => G.n;
  List<int> get o => o..clear();
  int get p => this?.p;
  int get q => o[q];
}

extension X on G {
  int get a => this.a;
  int get z => z;
}

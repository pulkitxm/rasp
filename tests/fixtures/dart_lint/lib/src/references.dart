import 'print.dart' as path;

class A {
  int f = 1;
  int path = 1;
  int _p = 1;
  static int s = 1;
  set o(int x) {}
  int g;
  A(this.g) : this.f = 1, super() {
    this.f = 1;
    this.g = 2;
  }
  A.shadowed(int f, this.g) : f = f {
    this.f;
  }
  A.optional([this.f = 1, this.g = 2]) {
    this.f = 1;
  }
  List<int> get list => [];
  call() {}
  void method(int g) {
    this.f;
    this.g;
    this.f = 1;
    this.g = 1;
    this.method(1);
    this.toString();
    this.hashCode;
    this?.f;
    this..f;
    (this).f;
    this.f.abs();
    this.f++;
    ++this.f;
    this.o = 1;
    this.path;
    this.call();
    this();
    '${this.f}${this.g}';
    () {
      this.f;
      int f = 1;
    };
    for (var f in this.list) {}
    for (var list in this.list) {}
    for (var f = this.f; ; ) {}
    if (this._p case var _p) {
      this._p;
    }
    void o() {}
    this.o = 1;
  }

  void generic<g>() {
    this.g;
  }

  late int lazy = this.f;
}

enum E {
  a;

  int get i => 1;
  int get j => this.i;
  void m() {
    this.a;
  }
}

extension X on A {
  int get k => 1;
  int get f => this.f;
  void m() {
    this.k;
    this.f;
  }
}

extension Y on void Function() {
  void a() {
    this.call();
  }

  void b() {
    this.a();
  }
}

extension type T(int i) {
  int get j => this.i;
}

mixin M {
  int m = 1;
  void x() {
    this.m;
    this.x();
  }
}

class Primary(int a, final int b, this.c, {int d = 1}) {
  int c;
  int a = a;
  int e = a;
  late int h = this.a;
  this : assert(a == 1) {
    this.a = a;
    this.b;
    this.c;
    this.e;
    this.d;
  }
  int d = 1;
  int g() => this.a;
}

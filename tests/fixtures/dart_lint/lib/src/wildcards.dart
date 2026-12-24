typedef void Callback(_, __);

class A {
  int? __;
  A(int __);
  A.a(this.__);
  A.b({int __ = 1});
  A.c(int __) : __ = __;
  factory A.d(__) => throw 1;
  set s(__) {}
  operator +(__) => 1;
  void x(void f(int _, int __), [int ___ = 1]) {}
  int y(int __, int ___) => __;
  void Function(int __)? g;
  void z(__) {
    () => __;
    [1].map((__) => __);
    [1].fold(0, (_, __) => 1);
    try {} catch (_, __) {}
    try {} catch (__) {}
    var __ = 1, ___ = 2;
    ___++;
    for (int __ = 0; ;) {}
    for (final __ in [1]) {}
    void ____(__) {}
    var (_____, b) = (1, 2);
  }

  void type<_, __>() {}
}

class Primary(int __, int ___) {
  this {
    ___;
  }
}

extension type T(int __) {}

var f = (_, __) {};

void h(_, __) {}

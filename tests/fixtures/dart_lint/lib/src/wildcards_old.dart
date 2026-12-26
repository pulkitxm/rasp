// @dart=3.6
import 'dart:math' as ___;

class A {
  int _ = 1;
  A(this._) {
    _;
  }
  A.b(this._) : assert(_ == 1);
  int a(int _, int __) => _ + __ + ___.pi.toInt();
  int b() => _;
  void c(_) {
    _();
    _.foo;
    _.foo();
    _ = 1;
    _++;
    this._;
    d(_: _);
    '$_ ${_}';
    var x = [_];
    var __ = 1;
    __ = 2;
    (__, x) = (1, []);
  }

  void d({_}) {
    try {} catch (_, __) {
      _;
      __;
    }
    for (var _ in [1]) _;
    for (_ in [1]) _;
    void ____() {}
    ____();
    if (1 case var ___) ___;
  }
}

var g = (_, __, _a) {
  _;
  __;
  _a;
};

import 'meta.dart';

int a = 1;

/// Documented.
int b = 1;
int _c = _c;
int get d => 1;
set d(int x) {}

/// Documented.
int get e => 1;
set e(int x) {}
set f(int x) {}
void main() {}
void longer(/* 日本 */ int x) {}
typedef T = int;
typedef void U();

class A {
  A();
  A.named();
  A._private();
  factory A.other() => A();
  int a = 1, _b = 2;
  static int c = 1;
  int get d => 1;
  set d(int x) {}

  /// Documented.
  int get e => 1;
  set e(int x) {}
  void f() {}
  void _g() {}
  String toString() => '';
  bool operator ==(Object other) => true;
  int operator +(int x) => 1;
}

class B extends A {
  int a = 2;
  int get d => 2;
  void f() {}
  void h() {}
  @override
  int get e => 2;
}

class C extends B implements Comparable<C> {
  int compareTo(C other) => 1;
  void h() {}
  void i() {}
}

mixin M on B {
  void i() {}
  void h() {}
}

class D = A with M;

enum E {
  a,

  /// Documented.
  b;

  const E();
  int get index2 => 1;
  static int c = 1;
}

extension on int {
  void a() {}
}

extension X on int {
  void a() {}
}

extension type Y(int i) {
  Y.named(this.i);
  void a() {}
}

sealed class S {
  S();
  void a() {}
}

abstract interface class I {
  I();
}

abstract class J {
  J();
}

class _P {
  _P();
  int a = 1;
}

@internal
class Q {
  Q();
  int a = 1;
}

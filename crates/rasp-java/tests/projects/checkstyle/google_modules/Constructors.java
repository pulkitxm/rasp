class A {
  A(int a) {}
  A() {}
  A(int a, int b) {}
  A(long a) {}
  A(int a, int b, long c) {}
  void f() {}
  A(char a, int b, long c, int d) {}
  A(char a) {}
  class I {
    I(int a, int b) {}
    I(int a) {}
    I(long a) {}
    I(int a, int b, int c) {}
  }
  A(I a) {}
  static class S { S(S this, int a) {} int x; S(int a) {} ; S() {} }
  record R(int x, int y) { R { } R(int x) { this(x, 1); } R(int a, int b, int c) { this(1, 2); } R() { this(1); } }
  record Q(int x, int y) { Q(int x) { this(x, 1); } Q { } }
  enum E { A; E() {} E(int... a) {} E(int a, int b) {} E(char a) {} }
  enum F { A(1) { void f() {} }; F(int a) {} F() {} }
  static class T { T() {} T(int a) {} T(char a) {} T(int a, int b) {} int g; T(long a) {} T(long a, long b) {} T(long a, long b, long c) {} T(short a) {} }
}

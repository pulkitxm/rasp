package t;
class Nest {
  static int n;
  Nest() {
    class L { L() { n = 1; class M { M() { n = 2; } } } int k = n = 3; { n = 4; } }
    new Object() { { n = 5; } };
  }
  Nest(int a) { this(); n = 6; }
  Nest(String a) { this(n = 7); }
}
class NestBase { NestBase(int i) { } NestBase() { super(); } }
class NestSub extends NestBase { static int k; NestSub() { super(k = 1); } }

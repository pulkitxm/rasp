typedef Num = num;

extension A<T extends num> on T {
  int abs() => 1;
  int own() => 1;
  f() {
    this.abs();
    this.own();
  }
}

extension B on String? {
  int length() => 1;
  f() {
    this.length();
  }
}

enum N { a, b }

extension C on N {
  int name() => 1;
  int index() => 1;
  int own() => 1;
  f() {
    this.name();
    this.index;
    this.own();
  }
}

extension D<T> on T {
  int own() => 1;
  f() {
    this.own();
    this.hashCode;
  }
}

class K {
  int a = 1;
}

extension F on K {
  int own() => 1;
  int a() => 1;
  f() {
    this.own();
    this.a;
  }
}

class L {
  L(this.x, this.y);
  final num x;
  final Num y;
}

class O extends L {
  O(num super.x, Num super.y);
}

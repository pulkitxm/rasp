mixin M {
  int _a = 1;
  int get a => _a;
  set a(int v) => _a = v;
}

enum N {
  x;
  static int _a = 1;
  int get a => _a;
  set a(int v) => _a = v;
}

extension type X(int i) {
  external int _a;
  int get a => _a;
  set a(int v) => _a = v;
}

extension Y on int {
  static int _a = 1;
  int get a => _a;
  set a(int v) => _a = v;
}

class C {
  static int _a = 1;
  int get a => _a;
  set a(int v) => _a = v;
}

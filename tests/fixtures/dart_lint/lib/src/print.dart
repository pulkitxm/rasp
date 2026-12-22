import 'dart:core' as core;
import 'dart:core';

const kDebugMode = true;

void debug(int x) {
  print('a');
  core.print('b');
  [1].forEach(print);
  use(print, a: print);
  var p = print;
  print.call('z');
  if (kDebugMode) print('a');
  A(print);
  new A(print);
  use((print));
  use(() => print(1));
}

void use(x, {a}) {}

class A {
  A(x);
  void print(x) {
    print(1);
  }
}

void local() {
  void print(x) {}
  print(1);
}

void parameter(void print(int x)) {
  print(1);
}

@A2(print)
var z = 1;

class A2 {
  const A2(x);
  void m() {
    print(1);
  }
}

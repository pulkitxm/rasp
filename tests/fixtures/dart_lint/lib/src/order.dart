library Some.Name;

export 'print.dart' show b, a;
import 'print_own.dart' hide y, x, X;
import 'dart:math' show pi, max, min, Random;
import 'package:demo/misc.dart' hide A, a, B;

int a = 1, b = 2;
int c = 1,
    d = 2;

class A {
  int a = 1, b = 2;
  static const int c = 1, d = 2, e = 3;
}

void f(int x) {
  int a = 1, b = 2;
  for (var i = 0, j = 1; i < j; i++) {}
  switch (x) {
    case 1:
      print(a);
      break;
    case 2:
      break;
    case 3:
    case 4:
      print(b);
      return;
    case 5:
      {
        print(a);
        break;
      }
    case 6:
      print(a);
      break; // é
    default:
      print(a);
      break;
  }
  outer:
  while (true) {
    switch (x) {
      case 1:
        print(a);
        break outer;
      case 2:
        // nothing
        break;
      default:
        break;
    }
  }
  try {
    throw 1;
  } catch (_) {
    throw 2;
  } finally {
    throw 3;
  }
}

void g() {
  try {
    g();
  } finally {
    void h() {
      throw 1;
    }

    h();
    g(() => throw 2);
    if (a == 1) throw 3;
    try {
      throw 4;
    } catch (_) {}
  }
}

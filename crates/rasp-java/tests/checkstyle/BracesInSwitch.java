package a;

class B2 {
  void f(int a) {
    try {
      f(1);
    } catch (Exception e) {}
    try {
      f(1);
    } catch (Exception e) { }
    try {
      f(1);
    } catch (Exception e) {
    }
    try {
      f(1);
    } catch (Exception e) {/**/}
    try {
      f(1);
    } catch (Exception e) {
      /**/
    }
    try {
      f(1);
    } finally {}
    if (a > 0) {}
    if (a > 0) {
    }
    if (a > 0) {
    } else {
    }
    if (a > 0) {} else {}
    while (a > 0) {}
    for (;;) {}
    for (;;) { }
    do {} while (a > 0);
    {}
    { f(1); }
    { f(1);
    }
    {
      f(1);
    } f(2);
    if (a > 0) {
      f(1);
    } f(2);
    if (a > 0) {
      f(1);
    } // comment
    if (a > 0) {
      f(1);
    } /* c */ else {
      f(1);
    }
    if (a > 0) { // comment
      f(1);
    }
    if (a > 0) { /* comment */
      f(1);
    }
    if (a > 0) { /* comment */ f(1);
    }
    if (a > 0)
      // c
      f(1);
    synchronized (this) {}
    switch (a) {}
    switch (a) {
    }
    switch (a) { default: }
    switch (a) { default: f(1); }
    switch (a) {
      default: {}
    }
    switch (a) {
      default: { f(1); }
    }
    switch (a) {
      default:
      {
        f(1);
      }
    }
    switch (a) {
      default:
      {
        f(1);
      }
      case 1: {
        break;
      } case 2: {
        break;
      }
    }
    Runnable r = () -> {};
    Runnable r2 = () -> { };
    Runnable r3 = () -> {
    };
    g(() -> { f(1); }, () -> {
      f(1);
    }, () -> {
      f(1); });
    int[] x = { 1, 2 };
    int[] y = {
      1
    };
  } int q;

  void z() {
    f(1);
  }}

class B3 { }

class B4 { int a; }

class B5 { int a;
}

class B6 {
  int a; }

class B7 {} class B8 {}

interface B9 {}
@interface B10 {}
enum B11 {}
enum B12 { A }
enum B13 { A; }
enum B14 { A {}, B {
} }
record B15() {}
record B16() { B16 {} }
class B17 { B17() {} static {} {} }
class B18 { B18() {
  } static {
  } {
  } }
class B19
{ int a;
}
class B20 { static
  { f(1);
  }
  static
  {
  }
  static {}
}
class B21 {
  void a(int a) { }
  void b(int a)
  { }
  void c(int a)
  {}
  void d(int a) { // c
  }
  void e(int a) { return;
  }
  void g(int a) { /* c */ }
  void h(int a,
      int b)
  {
  }
}

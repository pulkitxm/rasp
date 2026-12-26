package a;

/** Doc. */
public class Blocks
{
  int f(int a) {
    if (a > 0) return 1;
    else if (a < 0) return 2;
    else return 3;
  }

  void g(int a)
  {
    if (a > 0) {
      f(1);
    } else if (a < 0) f(2);
    else {
      f(3); }
    if (a > 0) { f(1); }
    if (a > 0) {
      f(1);
    }
    else
    {
      f(3);
    }
    for (int i = 0; i < 3; i++) f(i);
    for (int i : new int[0]) f(i);
    for (;;);
  }

  void h(int a) {
    while (a > 0) a--;
    while (a > 0);
    do a++; while (a < 4);
    do {
      a++;
    } while (a < 5);
    do { a++; } while (a < 5);
    try {
      f(1);
    }
    catch (Exception e) {
    }
    catch (RuntimeException expected) {}
    finally {
      f(2);
    }
    try { f(1); } catch (Exception e) { f(2); } finally { f(3); }
    try {
      f(1);
    } catch (Exception e) { /* why */ }
    try {
      f(1);
    } catch (Exception e) {
      // why
    }
    try {
      f(1);
    } catch (Exception e) {
      ;
    }
    synchronized (this) { f(1); }
    synchronized (this)
    {
      f(1);
    }
    f(1); f(2);
    int b = 1; int c = 2;
    f(1); ;
  }

  void s(int a) {
    switch (a) {
      case 1: f(1);
      case 2:
        f(2);
        break;
      case 3: {
        f(3);
      }
      case 4:
        f(4);
        // fall through
      case 5:
      case 6:
        return;
    }
    switch (a) {
      case 1 -> f(1);
      case 2 -> {
        f(2);
      }
      case 3 -> { f(3); }
      default -> {}
    }
    int r = switch (a) {
      case 1 -> 2;
      default -> { yield 3; }
    };
    switch (a) {
      default:
        f(1);
      case 1:
        f(2);
    }
    Runnable x = () -> { f(1); };
    Runnable y = () ->
    {
      f(1);
    };
    Runnable z = () -> {
      f(1); };
    Object o = new Object()
    {
      int q;
    };
    Object p = new Object() {
      int q; };
  }

  Blocks() { f(1); }

  void e() {}

  void e2() { }

  void e3() {
  }

  void one() { return; }

  static { System.out.println(); }

  { f(1); }

  enum E { A, B }

  enum F {
    A { void a() {} },
    B
    {
      void a() {}
    };
  }

  interface I { int a(); }

  @interface J { int a() default 1; }

  record R(int a) { }

  record S(int a) {
    S {
      a = 1; }
  }
}

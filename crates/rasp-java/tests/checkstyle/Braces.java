package a;

class Braces {
  @A(b = C.D)
  enum E1 { A, B }
  @A
  enum E2 { A, B }
  @A enum E3 { A, B }
  public
  enum E4 { A, B }
  public enum
      E5 { A, B }
  /** a */
  enum E6 { A, B }
  enum E7
      implements B { A, B }
  @A enum E8 { A, B;
  }
  @A enum E9 { }
  @A enum F1 {}
  @A enum F2 {
    A }
  @A enum F3 { A;
    int a; }
  @A(1) enum F4 { A }
  @A public enum F5 { A }
  public static enum F6 { A }
  static enum F7 { A }
  @SuppressWarnings("a") enum F8 { A }
  enum F9 implements B { A }
  @A enum G1
  { A }
  @A enum G2
  {
    A }
  static @A enum G3 { A }
  strictfp @A enum G4 { A }
  void f(int a) {
    if (a > 1) {
      a++;
    }
    // c
    else {
      a++;
    }
    if (a > 1) {
      a++;
    } // c
    else {
      a++;
    }
    if (a > 1) {
      a++;
    } /* c */
    else {
      a++;
    }
    if (a > 1) {
      a++;
    }
    /* c */ else {
      a++;
    }
    if (a > 1) {
      a++;
    } /* c */ else {
      a++;
    }
    if (a > 1) {
      a++;
    }
    else {
      a++;
    }
    if (a > 1) {
      a++;
    }
    else
      a++;
    if (a > 1) {
      a++;
    }
    /** c */
    else a++;
    if (a > 1) {
      a++;
      /* c */ }
    else a++;
    if (a > 1)
      try {
        a++;
      } catch (E e) {
        a++;
      }
    else
      try {
        a++;
      }
      // c
      catch (E e) {
        a++;
      }
      // c
      finally {
        a++;
      }
    try {
      a++;
    } // c
    catch (E e) {
      a++;
    } // c
    finally {
      a++;
    } /* c */ a++;
    if (a > 1) if (a > 2) {
      a++;
    } else {
      a++;
    }
    else {
      a++;
    }
    if (a > 1) while (a > 1) {
      a++;
    } else {
      a++;
    }
    if (a > 1) while (a > 1) {
      a++;
    }
    else {
      a++;
    }
    do {
      a++;
    }
    // c
    while (a > 1);
    do {
      a++;
    } // c
    while (a > 1);
    if (a > 1) {
      a++;
    }

    // c

    else if (a > 2) {
      a++; } // c
    else if (a > 3) { a++; }
    // c
    else a++;
    if (a > 1) {} // c
    else {}
    if (a > 1) { } // c
    else { } // d
    if (a > 1) {}
    // c
    else {}
    try {} // c
    finally {} // d
    if (a > 1) {}
    else {}
    if (a > 1) {} /* c */ else {} /* d */ a++;
    if (a > 1) { } /* c */ else { } /* d */ a++;
    if (a > 1) { a++; } /* c */ else { a++; }
    if (a > 1) {} else if (a > 2) {} // c
    if (a > 1) {} else if (a > 2) {}
    // c
    a++;
    try {} catch (E e) {} // c
    catch (F e) {}
    // d
    if (a > 1) {
      a++;
    } /* c */ a++;
    while (a > 1) {
      a++;
    } /* c
     */ a++;
    while (a > 1) {
      a++;
    } /* c
    */
    if (a > 1) do {
      a++;
    } while (a > 1); else a++;
    if (a > 1) synchronized (a) {
      a++;
    } else a++;
    if (a > 1) switch (a) {
      default:
    } else a++;
    if (a > 1) switch (a) {
      default:
    }
    else a++;
    if (a > 1) x: {
      a++;
    } else a++;
    if (a > 1) try {
      a++;
    } finally {
      a++;
    } else a++;
    if (a > 1) if (a > 2) {
      a++;
    } else if (a > 3) {
      a++;
    } else {
      a++;
    } else a++;
  }
}

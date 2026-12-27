package t;

import java.util.function.*;
import org.apache.commons.logging.Log;
import org.apache.commons.logging.LogFactory;

class Assigned extends Base {
  static int count;
  static final int FIXED = 1;
  static final int BLANK;
  int own;
  Assigned next;
  static Assigned shared;
  static int[] cells;

  static { BLANK = 1; count = 2; }
  { count = 3; }

  Assigned() {
    count = 1;
    count++;
    --count;
    count += 2;
    (count) = 3;
    Assigned.count = 4;
    this.count = 5;
    next.count = 6;
    shared = this;
    shared.own = 1;
    shared.next.count = 7;
    cells[0] = 1;
    own = count;
    inherited = 1;
    Base.inherited = 2;
    super.inherited = 3;
    Outer.value = 1;
    Integer.MAX_VALUE = 1;
    unknown = 1;
    Unknown.thing = 1;
    int local = -count;
    Runnable r = () -> count = 8;
    Runnable q = () -> { count = 9; };
    new Object() { void x() { count = 10; } int k = count++; };
    class Local { void x() { count = 11; } }
    if ((count = 2) > 1) return;
    boolean b = !(count++ > 1);
    t.Assigned.count = 12;
  }

  Assigned(int count) { count = 1; this.count = count; }
  void method() { count = 1; }
  enum E { A; static int n; E() { n = 1; } }
  record R(int i) { static int n; R { n = 1; } }
  record S(int i) { static int n; S(int i) { n = 1; this.i = i; } }
  interface I { int K = 1; class C { C() { K = 2; } } }
}

class Base { static int inherited; }
class Outer { static int value; static class In { In() { value = 2; Outer.value++; } } }

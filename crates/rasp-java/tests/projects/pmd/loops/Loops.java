package p;
import java.util.*;
class Loops {
  static final int K = 3; int fld = 1; int[] fa; List<Object> list; static final int J = 2;
  void copy(int[] a, int[] b, Object[] o, String[] s, int[][] m, ArrayList<Object> al, Collection<Object> col) {
    int two = 2; int n = a.length;
    for (int i = 0; i < 10; i++) { a[i] = b[i]; }
    for (int i = 0; i < 10; i++) a[i] = b[i];
    for (int i = 0; i < 10; ++i) a[i] = b[i + 1];
    for (int i = 0; i < 10; i += 1) a[i + two] = b[i];
    for (int i = 0; i < 10; i += 2) a[i] = b[i];
    for (int i = 0; i < 10; i -= 1L) a[i] = b[i];
    for (int i = 0; i < 10; i += 1.5) a[i] = b[i];
    for (int i = 0; i < 10; i = i + 1) a[i] = b[i];
    for (int i = 0; i < 10; i++) a[i] = b[n - i];
    for (int i = 0; i < 10; i++) a[a.length - i] = b[b.length - i];
    for (int i = 0; i < 10; i++) a[a.length] = b[b.length];
    for (int i = 0; i < 10; i++) { a[i] = b[i]; b[i] = a[i]; }
    for (int i = 0; i < 10; i++) { a[i] = b[i]; if (a == b) break; }
    for (int i = 0; i < 10; i++) { a[i] = b[i]; if (a == b) return; }
    for (int i = 0; i < 10; i++) { a[i] = b[i]; if (a == b) continue; }
    for (int i = 0; i < 10; i++) { a[i] = b[i]; Runnable r = () -> { return; }; }
    for (int i = 0; i < 10; i++) { switch (i) { case 1: a[i] = b[i]; break; default: { a[0] = 1; } } }
    for (int i = 0; i < 10; i++) { switch (i) { case 1: { a[i] = b[i]; break; } default: { a[0] = 1; } } }
    for (int i = 0; i < 10; i++) if (n > 1) a[i] = b[i];
    for (int i = 0; i < 10; i++) for (int j = 0; j < 10; j++) a[i] = b[j];
    for (int i = 0; i < 10; i++) { for (int j = 0; j < 10; j++) a[j + i] = b[i + j]; }
    for (int i = 0; i < 10; i++) { for (int j = 0; j < 10; j++) { m[i][j] = m[j][i]; } }
    for (int i = 0; i < 10; i++) this.fa[i] = b[i];
    for (int i = 0; i < 10; i++) this.fa[i] = fa[n];
    for (int i = 0; i < 10; i++) a[i] = b[J];
    for (int i = 0; i < 10; i++) a[K] = b[fld];
    for (int i = 0; i < 10; i++) a[i] = b[f(i)];
    for (int i = 0; i < 10; i++) (a[i]) = (b[(i)]);
    for (int i = 0; i < 10; i++) a[i] += b[i];
    for (int i = 0; i < 10; i++) { int z = a[i] = b[i]; }
    for (int i = 0; i < 10; f(i++)) a[i] = b[i];
    int i = 0, k; k = 0;
    while (i < 3) { a[i] = b[i]; i++; }
    while (i < 3) a[i] = b[i++];
    do { a[k] = b[i]; } while (i < 3);
    do a[k] = b[k]; while (i < 3);
    while (i < 3) { synchronized (this) { a[k] = b[k]; } }
    for (int q : a) { a[q] = b[q]; }
    for (int i2 = 0; i2 < o.length; i2++) { list.add(o[i2]); }
    for (int i2 = 0; i2 < o.length; i2++) list.add(o[i2]);
    for (int i2 = 0; i2 < s.length; i2 += 1) { al.add(s[i2]); col.add(s[i2]); al.add(0, s[i2]); al.add((s[i2])); al.add(s[k]); al.add(s[i2 + 1]); }
    for (int i2 = 0; i2 < a.length; i2++) { list.add(a[i2]); }
    for (int i2 = 0; (i2 < (s.length)); i2++) { if (i2 > 1) list.add(s[i2]); }
    for (int i2 = 0; i2 < s.length; i2++) if (i2 > 1) list.add(s[i2]);
    for (int i2 = 0; i2 < s.length; i2++) if (i2 > 1) list.add(s[i2]); else if (i2 > 3) list.add(s[i2]);
    for (int i2 = 0; i2 < s.length; i2++) while (i2 > 1) list.add(s[i2]);
    for (int i2 = 0; i2 < s.length; i2++) while (i2 > 1) if (i2 > 3) list.add(s[i2]);
    for (int i2 = 0; i2 < s.length; i2++) lab: list.add(s[i2]);
    for (int i2 = 0; i2 < s.length; i2++) { { list.add(s[i2]); } list.add(s[i2]); }
    for (int i2 = 1; i2 < s.length; i2++) { list.add(s[i2]); }
    for (int i2 = 0; i2 < n; i2++) { list.add(s[i2]); }
    for (int i2 = 0, x = 5; i2 < s.length; x++) { list.add(s[x]); }
    for (int i2 = 0; ; i2 += s.length, i2++) { list.add(s[i2]); }
    for (long i2 = 0; i2 < s.length; i2++) { list.add(s[(int) i2]); }
    for (var i2 = 0; i2 < s.length; i2++) { list.add(s[i2]); }
    for (Object x : o) { list.add(x); } for (String x : s) list.add(x); for (String x : s) if (x == null) list.add(x); for (int x : a) list.add(x); for (Object x : list) al.add(x); for (String x : s) { list.add(x); al.add((x)); list.add(k); add(x); } for (Object x : getO()) list.add(x);
    for (Object x : (o)) { for (Object y : o) { list.add(x); } }
  }
  Object[] getO() { return null; } boolean add(Object o) { return false; } int f(int i) { return i; }
  Loops(int[] a, int[] b) { int two = 2; int[] zero = {0}; int c; for (int i = 0; i < 1; i++) a[i] = b[two]; for (int i = 0; i < 1; i++) a[i + two] = b[i]; new Object() { void q() { int four = 4; for (int i = 0; i < 1; i++) a[i + two + four] = b[i]; } }; }
}
class Alloc {
  Object fo; Collection<Object> col; List<Object> li; Map<Object, Object> map;
  Object f(Object[] arr, int[] ia, Object p) throws Exception {
    for (Object x = new Object(); x != new Object(); x = new Object()) { p = new Object(); }
    for (Object x : new Object[] {new Object()}) { p = new int[3]; p = new int[] {1}; int[] z = {1}; }
    while (true) { throw new Exception(new String()); }
  }
  Object g(Object[] arr, int[] ia, Object p) throws Exception {
    while (p == null) { return new Object(); }
    do { p = new Object(); break; } while (new Object() == p);
    while (p == null) { Object a = new Object(), b = new Object(); break; }
    while (p == null) { Object a = new Object(), b = new Object(); ; break; }
    while (p == null) { if (p == p) { p = new Object(); } break; }
    while (p == null) { if (p == p) p = new Object(); break; }
    while (p == null) { switch (1) { case 1: p = new Object(); break; default: } }
    while (p == null) { switch (1) { case 1: p = new Object(); break; default: } break; }
    while (p == null) { arr[0] = new Object(); arr[0] = (new Object()); arr[0] = foo(new Object()); p = arr[0] = new Object(); arr[0] = p = new Object(); arr[new Integer(1)] = p; ia[0] += new Integer(1); (arr[0]) = new Object(); }
    while (p == null) { col.add(new Object()); li.add(0, new Object()); li.add(foo(new Object())); map.put(p, new Object()); foo(new Object()); new ArrayList<Object>(1).add(p); new HashSet<Object>(li) {{ add(new Object()); }}; map.values().add(new Object()); li.stream().map(x -> new Object()); }
    while (p == null) { Runnable r = () -> { Object q = new Object(); }; new Thread(() -> foo(new Object())) { Object z = new Object(); }; class Lo { Object q = new Object(); void m() { Object o = new Object(); } } }
    while (p == null) return foo(new Object());
    for (String s : new ArrayList<String>()) for (String t : new ArrayList<String>()) {}
    while (p == null) { class Lo { Object q = new Object(); } break; }
    for (int i = 0; i < new int[1].length; i++) { try (AutoCloseable c = new AC()) { } catch (Exception e) { throw new Exception(new Exception()); } }
    return null;
  }
  Object foo(Object o) { return o; } enum E { A(new Object()); E(Object o) { this(); while (true) { new E2(); } } E() {} } static class E2 { E2() {} } static class AC implements AutoCloseable { public void close() {} }
}
sealed interface Se permits Sa, Sb {} record Sa() implements Se {} record Sb() implements Se {}
class Sw { enum Q { A, B; } Q q; enum W { A, B { }; }
  void f(int i, Se se, boolean b, W w, String s, Object o, Thread.State ts) {
    switch (i) {} switch (i) { case 1: } switch (i) { case 1: case 2: } switch (i) { case 1, 2: } switch (i) { case 1, 2, 3: } switch (i) { case 1: default: } switch (i) { case 1, 2: default: } switch (i) { default: } switch (i) { case 1, 2, 3, 4: } switch (i) { case 1, 2, 3: default: }
    switch (q) { case A: case B: } switch (q) { case A: } switch (q) { case A: case B: default: } switch (q) { case A: default: } switch (w) { case A: case B: } switch (w) { case A: }
    switch (se) { case Sa a -> {} case Sb x -> {} } switch (se) { case Sa a -> {} default -> {} } switch (o) { case String x when x.isEmpty() -> {} default -> {} } switch (o) { case null -> {} default -> {} } switch (o) { case null, default -> {} }
    int z = switch (i) { case 1 -> 2; default -> 3; }; int y = switch (q) { case A -> 1; case B -> 2; }; switch (ts) { case NEW -> {} } switch (s) { case "a" -> {} case "b" -> {} }
  } }

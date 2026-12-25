package t;

import java.util.*;
import java.util.function.*;
import missing.Thing;

class Equality<T, S extends String, N extends Enum<N>> {
  enum Color { RED, GREEN }
  static final Object NONE = new Object();
  static final Object LOW_a = new Object();
  static final String FIXED = "fixed";
  static final Color BEST = Color.RED;
  Object a, b, $1, _x, X9;
  String s, r;
  Integer i;
  int n;
  Thing thing;
  T t;
  S text;
  N num;
  Class<?> kind;
  int[] array;
  Equality<T, S, N> next;
  List<String> list;

  boolean objects(Object o, Object p) {
    boolean v = o == p || o != p;
    v |= (o) == (p);
    v |= ((o == p));
    v |= o == this;
    v |= this != p;
    v |= o == null || null == p;
    v |= o == NONE || NONE != p;
    v |= o == LOW_a;
    v |= o == Equality.NONE;
    v |= o == Equality.LOW_a;
    v |= o == next.a;
    v |= o == next.X9;
    v |= a == $1;
    v |= a == _x;
    v |= a == X9;
    v |= Color.RED == Color.GREEN;
    v |= BEST == Color.GREEN;
    v |= o == Color.GREEN;
    v |= kind == String.class;
    v |= o == String.class;
    v |= num == num;
    v |= t == o;
    v |= t == t;
    v |= thing == o;
    v |= thing == thing;
    v |= i == n;
    v |= i == i;
    v |= i == 3;
    v |= array == array;
    v |= array == o;
    v |= list.get(0) == o;
    v |= o == new Object();
    v |= o == (Object) p;
    v |= o == (Runnable) () -> { };
    v |= unknown == o;
    v |= unknown() == o;
    v |= o == (v ? p : o);
    v |= o.equals(p) == p.equals(o);
    v |= getClass() == o.getClass();
    v |= o == super.toString();
    v |= Thread.State.NEW == Thread.currentThread().getState();
    v |= array.length == n;
    v |= o == p == v;
    v |= o < p;
    v |= o == Equality.this;
    v |= X9 == next.X9;
    v |= o == É;
    return v;
  }

  Object É;

  public boolean equals(Object o) {
    Predicate<Object> f = x -> x == o;
    new Object() {
      boolean inner(Object q) { return q == o; }
    };
    return o == this;
  }

  static boolean equals(Object o, Object p) { return o == p; }
  boolean Equals(Object o) { return o == this; }
  Equality(Object o) { boolean v = o == a; }
  { boolean v = a == b; }
  boolean field = a == b;

  void strings(String p, Object o, CharSequence c) {
    boolean v = s == p || s != p;
    v |= "x" == s;
    v |= s == FIXED;
    v |= "a" == "b";
    v |= s == null;
    v |= s == o;
    v |= s == c;
    v |= text == s;
    v |= text == text;
    v |= (s) != (p + "x");
    v |= p.trim() == s.trim();
    v |= s == String.valueOf(1);
    v |= s == String.class.getName();
    v |= s == unknown;
    v |= s == (String) o;
    v |= s == """
        block""";
    v |= list.get(0) == list.get(1);
    for (var x : list) v |= x == s;
  }

  void nans(double d, float f, Double e) {
    boolean v = d == Double.NaN || Double.NaN != d;
    v |= d < Double.NaN;
    v |= d <= Double.NaN;
    v |= d > Double.NaN;
    v |= d >= (Double.NaN);
    v |= f == Float.NaN;
    v |= f == Other.NaN;
    v |= d == NaN;
    v |= d == this.NaN;
    v |= d == this.next.NaN;
    v |= d == -Double.NaN;
    v |= Double.NaN + 1 == d;
    v |= Double.isNaN(d) == v;
    v |= Double.NaN == Double.NaN;
    v |= d == Holder.NaN;
    v |= d == Boxed.NaN;
    double x = Double.NaN;
  }

  double NaN;
  static class Holder { static int NaN; }
  static class Boxed { static Double NaN; }

  void unused(String p, String q, Object o) {
    boolean v = p != null && q.equals(p);
    v = p != null && p.equals(q);
    v = null != p && q.equals(p);
    v = p != null && "x".equals(p);
    v = p != null && FIXED.equals(p);
    v = p != null && Equality.FIXED.equals(p);
    v = p != null && q.equals((p));
    v = p != null && q.equals(p.trim());
    v = p != null && q.equals(p) && v;
    v = p != null && v && q.equals(p);
    v = v && (p != null || v) && q.equals(p);
    v = q.equals(p) && p != null;
    v = p != null || q.equals(p);
    v = p == null && q.equals(p);
    v = p != null && !q.equals(p);
    v = p != null && (q.equals(p));
    v = p != null && q.equalsIgnoreCase(p);
    v = p != null && thing.equals(p);
    v = p != null && equals(p);
    v = p != null && super.equals(p);
    v = p != null && next.equals(p);
    v = p != null && Equality.equals(p, q);
    v = a != null && b.equals(a);
    v = this.a != null && b.equals(this.a);
    v = this.a != null && b.equals(a);
    v = a != null && b.equals(this.a);
    v = check(() -> p != null) && q.equals(p);
    v = (p != null) & q.equals(p);
    v = p != null && t.equals(p);
    v = p != null && list.equals(p);
    v = p != null && unknown.equals(p);
    v = p != null && Color.RED.equals(p);
    final String local = "local";
    v = p != null && local.equals(p);
    v = p != null && """
        block""".equals(p);
  }

  boolean check(BooleanSupplier s) { return s.getAsBoolean(); }

  void broken(String p, Equality<T, S, N> e, Integer k, int[] c) {
    boolean v = p != null || p.length() == 0;
    v = p == null && p.length() == 0;
    v = p == null || p.length() == 0;
    v = p != null && p.length() == 0;
    v = null == p && p.isEmpty();
    v = p == null && (p.isEmpty() || p.trim().isEmpty());
    v = p == null && s.equals(p);
    v = p == null & p.isEmpty();
    v = p != null | p.isEmpty();
    v = p != null ^ p.isEmpty();
    v = (p == null) && p.isEmpty();
    v = p == null == p.isEmpty();
    v = p == null != p.isEmpty();
    v = e.next == null && e.next.a == null;
    v = e.next == null && e.next.next.a == null;
    v = this.a == null && this.a.equals(b);
    v = this.a == null && a.equals(b);
    v = a == null && this.a.equals(b);
    v = this.next.a == null && next.a.equals(b);
    v = next.a == null && this.next.a.equals(b);
    v = getNext() == null && getNext().a == null;
    v = e.getNext() == null && e.getNext().getNext() == null;
    v = e.getNext() == null && e.getNext().a == null;
    v = e.getNext().next == null && e.getNext().next.a == null;
    v = e.find() == null && e.find().a == null;
    v = e.isIt() == null && e.isIt().equals(e);
    v = k == null && k > 3;
    v = k == null && k == 3;
    v = k == null && 3 == k;
    v = k == null && k == i;
    v = k == null && k != i;
    v = k == null && k < i;
    v = k == null && k instanceof Integer;
    v = k == null && k + 1 > 2;
    v = k == null && (k) + 1 > 2;
    v = p == null && p + "x" == null;
    v = c == null && c[0] == 1;
    v = c == null && c.length == 1;
    v = k != null || k.equals(k);
    v = k == null && check(k::isNaN);
    v = k == null && check(() -> k.equals(k));
    v = k == null && new Object() { boolean x() { return k.equals(k); } }.equals(k);
    v = e == null && e.new Inner().equals(e);
    v = unknown == null && unknown.x == null;
    v = unknown.x == null && unknown.x.y == null;
    v = Equality.NONE == null && Equality.NONE.equals(e);
    v = NONE == null && Equality.NONE.equals(e);
    v = super.toString() == null && super.toString().isEmpty();
    v = this.field == null && zork.field.x == null;
    v = p == null && p != null && p.isEmpty();
    v = p != null || p != null && p.isEmpty();
    v = p == null && (v = p.isEmpty());
    v = p != null && v || p.isEmpty();
    v = null == null && p.isEmpty();
    v = this == null && this.a.equals(b);
    v = e.next.next == null && e.next.next.next.a == null;
    v = Equality.this.a == null && Equality.this.a.equals(b);
    v = this.next == null && zork.next.a == null;
  }

  class Inner { }
  Equality<T, S, N> getNext() { return next; }
  Equality<T, S, N> find() { return next; }
  Equality<T, S, N> isIt() { return next; }
}

package t;

import java.lang.reflect.*;
import java.math.BigDecimal;
import java.security.*;
import java.util.*;

class Invocations implements PrivilegedAction<Object> {
  Collection<String> names;
  List<String> list;
  ArrayList<String> concrete;
  missing.Bag bag;
  String s;

  void cases(String p, Object o, Locale l, StringBuilder b, missing.Text t) {
    p.toLowerCase();
    p.toUpperCase();
    p.toLowerCase(l);
    p.toUpperCase(Locale.ROOT).toLowerCase();
    "x".toUpperCase();
    ("x" + p).toUpperCase();
    Integer.toHexString(1).toUpperCase();
    (Integer.toHexString(1)).toUpperCase();
    Integer.toHexString(1).trim().toUpperCase();
    Integer.toOctalString(1).toUpperCase();
    o.toString().toUpperCase();
    b.toString().toUpperCase();
    t.toUpperCase();
    t.name().toUpperCase();
    Character.toUpperCase('c');
    toUpperCase();
    ((String) o).toUpperCase();
    list.stream().map(String::toUpperCase);
    list.stream().map(x -> x.toUpperCase());
    list.forEach(x -> x.toLowerCase());
    unknown.toUpperCase();
    (p == null ? "a" : p).toUpperCase();
    String.valueOf(o).toUpperCase().concat("a".toLowerCase());
  }
  String toUpperCase() { return s; }

  void garbage(Runtime r) {
    System.gc();
    Runtime.getRuntime().gc();
    r.gc();
    System.runFinalization();
    r.runFinalization();
    gc();
    java.lang.System.gc();
    other.System.gc();
    Runnable q = System::gc;
  }
  void gc() { }

  void decimals(double d, float f, int i, char[] c) {
    new BigDecimal(1.0);
    new BigDecimal(d);
    new BigDecimal(f);
    new BigDecimal(i);
    new BigDecimal(1);
    new BigDecimal(1L);
    new BigDecimal("1.0");
    new BigDecimal(c);
    new BigDecimal(1.0) { };
    new java.math.BigDecimal(.1f);
    (new BigDecimal(1.0)).abs();
    new BigDecimal(1.0, null);
    new BigDecimal((Double) 1.0);
    new BigDecimal(Double.valueOf(d));
    new other.BigDecimal(1.0);
    new BigDecimal(unknown);
    new BigDecimal('c');
    java.util.function.Function<Double, BigDecimal> x = BigDecimal::new;
  }

  void arrays(Object o) {
    String[] a = (String[]) names.toArray();
    a = (String[]) list.toArray();
    a = (String[]) concrete.toArray();
    Object[] b = (Object[]) names.toArray();
    b = (java.lang.Object[]) names.toArray();
    a = (String[]) names.toArray(new String[0]);
    a = (String[]) names.toArray(new String[names.size()]);
    a = (String[]) bag.toArray();
    a = (String[]) (names.toArray());
    a = ((String[]) (names.toArray()));
    o = (Object) names.toArray();
    o = (String[][]) names.toArray();
    o = (int[]) names.toArray();
    o = (Object[][]) names.toArray();
    o = (List<String>[]) names.toArray();
    o = (String[]) names.stream().toArray();
    o = (String[]) toArray();
    o = (missing.Thing[]) names.toArray();
    o = (java.io.Serializable & Comparable<String>) names.toArray();
    o = (@Deprecated String[]) names.toArray();
    o = (@Deprecated Object[]) names.toArray();
  }
  Object[] toArray() { return null; }

  void temporaries(int i, Object o, Integer k) {
    new Integer(i).toString();
    new Long(i).toString();
    new Float(i).toString();
    new Byte((byte) i).toString();
    new Double(i).toString();
    new Short((short) i).toString();
    new Boolean(true).toString();
    new Character('c').toString();
    (new Integer(i)).toString();
    new Integer(i).toString(3);
    new Object().toString();
    k.toString();
    new java.lang.Integer(i).toString();
    o.toString();
    Integer.valueOf(i).toString();
    new other.Integer(i).toString();
    new Integer(i).intValue();
    k.toString(new Integer(3));
  }

  void access(Field f, Method m, Constructor<?> c, AccessibleObject a, boolean b) throws Exception {
    f.setAccessible(true);
    m.setAccessible(true);
    c.setAccessible(b);
    a.setAccessible(false);
    a.setAccessible((false));
    a.setAccessible(!b);
    AccessibleObject.setAccessible(new AccessibleObject[] { f }, true);
    AccessibleObject.setAccessible(new AccessibleObject[] { f }, false);
    Field.setAccessible(new Field[] { f }, true);
    f.setAccessible(false == b);
    unknown.setAccessible(true);
    setAccessible(true);
    java.util.stream.Stream.of(m).forEach(x -> x.setAccessible(true));
  }
  void setAccessible(boolean b) { }

  static class Plain {
    Field f;
    void outside(boolean b) {
      f.setAccessible(true);
      AccessController.doPrivileged(new PrivilegedAction<Object>() {
        public Object run() { f.setAccessible(true); return null; }
      });
      AccessController.doPrivileged((PrivilegedAction<Object>) () -> { f.setAccessible(true); return null; });
      AccessController.doPrivileged(new PrivilegedExceptionAction<Object>() {
        public Object run() { f.setAccessible(true); return null; }
      });
      Runnable r = () -> f.setAccessible(true);
      new PrivilegedAction<Object>() {
        public Object run() { new Object() { void x() { f.setAccessible(true); } }; return null; }
      };
      new PrivilegedAction<Object>() {
        public Object run() { new Thread(() -> f.setAccessible(true)); return null; }
      };
      PrivilegedAction<Object> q = () -> { Runnable z = () -> f.setAccessible(b); return null; };
    }
    class Action implements PrivilegedAction<Object> {
      public Object run() { f.setAccessible(true); return null; }
      class Inner { void x() { f.setAccessible(true); } }
      enum E { A; void x(Field f) { f.setAccessible(true); } }
      record Rec(Field f) { void x() { f.setAccessible(true); } }
    }
  }
}

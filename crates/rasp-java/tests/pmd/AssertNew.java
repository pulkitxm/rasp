package org.junit.jupiter.api;

import java.util.function.*;

public class Assertions {
  static final boolean YES = true;
  int n;

  static void assertTrue(boolean b) { }
  static void assertTrue(String m, boolean b) { }
  static void assertTrue(boolean b, String m) { }
  static void assertTrue(BooleanSupplier b) { }
  static void assertFalse(boolean b) { }
  static void assertFalse(String m, boolean b) { }
  static void assertEquals(Object a, Object b) { }
  static void assertEquals(boolean a, boolean b) { }
  static void assertEquals(String m, Object a, Object b) { }
  static void assertEquals(Object a, Object b, String m) { }
  static void assertEquals(int a, int b) { }
  static void assertEquals(double a, double b) { }
  static void assertEquals(double a, double b, double c) { }
  static void assertEquals(String m, double a, double b, double c) { }
  static void assertNotEquals(Object a, Object b) { }
  static void assertNotEquals(String m, Object a, Object b) { }
  static void assertNotEquals(boolean a, boolean b) { }
  static void assertEquals(Object a) { }
  static void assertInstanceOf(Class<?> c, Object o) { }

  void m(Object o, Object p, boolean b, boolean c, int i, int j, Integer k, String s, Boolean q, missing.Thing t) {
    assertTrue(o == p);
    assertTrue(o != p);
    assertFalse(o == p);
    assertFalse(o != p);
    assertTrue(o == null);
    assertTrue(null != o);
    assertFalse(o == null);
    assertFalse(null != o);
    assertTrue(i == j);
    assertTrue(i != j);
    assertTrue(k == j);
    assertFalse(i == j);
    assertFalse(k != j);
    assertTrue(k == k);
    assertTrue((o == p));
    assertTrue(!(o == p));
    assertTrue(!(!(o == p)));
    assertTrue(!b);
    assertFalse(!b);
    assertTrue(!o.equals(p));
    assertFalse(!o.equals(p));
    assertTrue(!(o.equals(p)));
    assertTrue(o.equals(p));
    assertFalse(o.equals(p));
    assertTrue(s.equals("x"));
    assertTrue(s.equalsIgnoreCase("x"));
    assertTrue(t.equals(o));
    assertTrue(equals(o));
    assertTrue(super.equals(o));
    assertTrue(o instanceof String);
    assertFalse(o instanceof String);
    assertTrue(o instanceof String x);
    assertTrue((o instanceof String));
    assertTrue(!(o instanceof String));
    assertTrue(i > j);
    assertTrue(b);
    assertTrue(true);
    assertTrue(false);
    assertTrue("m", o == p);
    assertTrue("m", o == null);
    assertTrue("m", o.equals(p));
    assertTrue("m", !b);
    assertTrue("m", o instanceof String);
    assertTrue(o == p, "m");
    assertTrue(!b, "m");
    assertTrue(() -> o == p);
    assertTrue(() -> !b);
    assertTrue(b && o == p);
    assertTrue(b == c);
    assertTrue(b == true);
    assertFalse("m", b != c);
    assertEquals(1, 2);
    assertEquals(1, 1);
    assertEquals("a", "b");
    assertEquals("a", "a");
    assertEquals("a", 1);
    assertEquals(1, 2L);
    assertEquals(1.0, 2.0);
    assertEquals(1.0, 2.0, 0.1);
    assertEquals("m", 1.0, 2.0, 0.1);
    assertEquals(true, false);
    assertEquals(true, true);
    assertEquals(YES, false);
    assertEquals(true, b);
    assertEquals(b, true);
    assertEquals(false, b);
    assertEquals(b, false);
    assertEquals((true), b);
    assertEquals(true, q);
    assertEquals(q, false);
    assertEquals("m", true, b);
    assertEquals("m", b, false);
    assertEquals(true, b, "m");
    assertEquals(null, o);
    assertEquals(o, null);
    assertEquals("m", o, null);
    assertEquals("m", null, o);
    assertEquals("m", null, "x");
    assertEquals("a", "b", "c");
    assertEquals("a", "b", "b");
    assertEquals(o, null, "m");
    assertEquals(null, null);
    assertEquals(null, true);
    assertEquals(o, true);
    assertNotEquals(true, b);
    assertNotEquals(b, false);
    assertNotEquals(null, o);
    assertNotEquals("m", o, null);
    assertNotEquals(1, 2);
    assertNotEquals(true, false);
    assertEquals(o);
    assertEquals(t, true);
    assertEquals(t.b(), true);
    assertEquals(unknown, true);
    assertEquals('a', 'b');
    Assertions.assertTrue(o == p);
    this.assertTrue(o == p);
    new Assertions().assertTrue(o == p);
    new Sub().assertTrue(o == p);
    Other.assertTrue(o == p);
    new Hiding().assertTrue(o == p);
    new Hiding().assertTrue(o instanceof String);
    assertTrue(unknown(o == p), 1, 2);
    assertEquals(0.0f, -0.0f);
    assertEquals((Object) 1, (Object) 2);
  }
  static class Sub extends Assertions { }
  static class Hiding extends Assertions { static void assertTrue(boolean b) { } static void assertInstanceOf(Object o) { } }
  static class Other { static void assertTrue(boolean b) { } }
  void inner(Object o) {
    new Hiding() { void x() { assertTrue(o == null); } };
  }
}

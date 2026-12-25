package org.junit;
@interface Test { Class<?> expected() default Object.class; }
@interface Rule {}
class Assert { static void assertEquals(Object a, Object b) {} static void assertEquals(String m, Object a, Object b) {} static void assertEquals(double a, double b, double c) {} static void assertEquals(float a, float b, float c) {}
 static void assertEquals(long a, long b) {} static void assertTrue(boolean b) {} static void assertTrue(String m, boolean b) {} static void assertNull(Object o) {} static void assertThat(Object a, Object b) {} static void fail() {} static void fail(String s) {} static void assertArrayEquals(Object[] a, Object[] b) {} static void assertSame(Object a, Object b) {} }
class Sub extends Assert { static void assertFalse(boolean b) {} }
class Not { static void assertTrue(boolean b) {} static void fail() {} }
class T {
  @Test public void a() { Assert.assertEquals(1, 2); Assert.assertEquals("a", "b"); Assert.assertEquals("a", 1, 2); Assert.assertEquals(1.0, 2.0, 3.0); Assert.assertEquals(1f, 2f, 3f); Assert.assertTrue(true); Assert.assertTrue("", true); }
  @Test public void b() { Assert.assertNull(null); Assert.assertThat(1, 2); Assert.fail(); Assert.fail("x"); Assert.assertArrayEquals(null, null); Assert.assertSame(1, 1); Sub.assertFalse(true); Sub.assertTrue(true); Not.assertTrue(true); Not.fail(); }
  @Test(expected = Exception.class) public void c() { }
  @Test() public void d() { }
  @org.junit.Test public void e() { new Not(); }
  void f() { Assert.assertTrue(true); }
}

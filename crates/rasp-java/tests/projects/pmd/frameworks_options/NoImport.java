class NoImport { @Test public void a() { assertTrue(1); } @org.junit.Test public void b() { Foo.assertTrue(true); assertEquals(1, 2); fail(); } @org.junit.Test public void c() { } }
class Tests extends UnknownBase { public void testA() { assertTrue(true); } @Override public void testB() { } }

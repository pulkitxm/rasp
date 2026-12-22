package a;
import static org.junit.Assert.*;
import org.junit.Test;
import org.junit.Rule;
import org.junit.Before;
import org.junit.Ignore;
import org.junit.Assert;
import org.junit.rules.ExpectedException;
import org.assertj.core.api.JUnitSoftAssertions;
import org.assertj.core.api.SoftAssertions;
public class TestFour2 {
    @Rule public ExpectedException thrown = ExpectedException.none();
    ExpectedException other;
    public void setUp() {}
    public void tearDown() {}
    public void setUp(int a) {}
    @Before public void before() { assert true; }
    @Test public void a() { assert 1 == 2 : "x"; if (true) { assertTrue(true); } }
    @Test public void b() { int x = 1 > 2 ? 1 : 2; Runnable r = () -> { assert x == 1; if (x == 1) { throw new RuntimeException(); } }; }
    @Test public void c() { new Object() { void m() { assert true; if (true) {} assertTrue(false); } }; }
    @Test(expected = Exception.class) public void d() { foo(); }
    @Test(timeout = 1) public void e() { foo(); bar(); }
    @Test public void f() { try { foo(); fail(); } catch (Exception e) { } }
    @Test public void g() { try { foo(); throw new Exception(); } catch (RuntimeException e) { foo(); } catch (Exception e) { /* x */ } }
    @Test public void h() { try { foo(); fail("x"); } catch (Exception e) { assertNull(e); } finally { } }
    @Test public void i() { try (java.io.InputStream s = null) { foo(); } }
    @Test public void j() { try (java.io.InputStream s = null) { this.fail(); } catch (Exception e) { ; } }
    void fail() {}
    @Test public void k() { thrown.expect(Exception.class); other.expect(null); }
    @Test public void l() { assertEquals(1, 2); assertEquals("x", 1, 2); assertEquals(1.0, 2.0, 0.1); assertEquals(1f, 2f, 0f); assertNotNull(null); assertThat(1, null); assertSame(this, this); assertNotSame("x", this); assertArrayEquals(null, null); Assert.fail(); Assert.assertTrue(true); org.junit.Assert.assertFalse(false); }
    @Test public void m() { Runnable r = () -> assertTrue(true); }
    @Test public void n() { Runnable r = () -> { Runnable q = () -> assertTrue(true); }; }
    @Test public void o() { verifyAll(); checkIt(); }
    @Test public static void p() { foo(); }
    @Test public int q() { switch (1) { case 1: break; } int z = switch (1) { default -> 1; }; for (;;) { } }
    @Test public void r() { while (true) {} }
    @Test public void s() { do {} while (true); }
    @Test public void t() { for (int i : new int[0]) {} }
    @Test public void u() { SoftAssertions s = new SoftAssertions(); s.assertThat(1).isEqualTo(2); }
    @Test public void v() { SoftAssertions s = new SoftAssertions(); s.assertThat(1).isEqualTo(2); s.assertAll(); }
    @Test public void w() { SoftAssertions.assertSoftly(x -> { }); }
    public void testX() {}
    public static void testY() {}
    void testZ() {}
    @Ignore public void testW() {}
    static void foo() {}
    void bar() {}
    void verifyAll() {} void checkIt() {}
    public abstract static class Base { @Test public void x() { } @Test public abstract void y(); }
}
class SoftRule { @Rule public final JUnitSoftAssertions softly = new JUnitSoftAssertions(); @Test public void a() { softly.assertThat(1); } @Test public void b() { softly.foo(); } @Test public void c() { foo(); } void foo() {} }
class SoftNoRule { public final JUnitSoftAssertions softly = new JUnitSoftAssertions(); @Test public void a() { softly.assertThat(1); } }

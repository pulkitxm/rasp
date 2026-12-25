package a;
import org.testng.annotations.Test;
import org.testng.annotations.BeforeMethod;
import org.testng.annotations.AfterSuite;
import org.testng.annotations.BeforeClass;
import org.testng.annotations.AfterClass;
import static org.testng.Assert.*;
public class NgTest2 {
    public void setUp() {} public void tearDown() {}
    @BeforeMethod public void q() { assert true; }
    @AfterSuite public void q2() { assert true; }
    @Test public void a() { }
    @Test(expectedExceptions = Exception.class) public void b() { }
    @Test public static void c() { assert true; }
    @Test public void d() { assertEquals(1, 2); assertEquals(1, 2); assertTrue(true); try { fail(); } catch (Exception e) {} }
}
class Ng2 { @BeforeClass void setUp() {} @AfterClass void tearDown() {} @Test void a() { fail("x"); } }
class Ng3 { void setUp() {} void tearDown() {} void test() {} }

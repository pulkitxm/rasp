package a;
import junit.framework.Test;
import junit.framework.TestCase;
import junit.framework.TestSuite;
import junit.framework.JUnit4TestAdapter;
public class ThreeTest2 extends TestCase {
    public void setUp() { assert true; }
    protected void tearDown() { assert true; }
    public void testA() { assertTrue(true); assert true; assertTrue(false); assertEquals(1, 1); }
    public void testB() { }
    void testC() { }
    public int testD() { return 1; }
    public void testE(int a) { }
    public void testF() { try { foo(); fail(); } catch (Exception e) { } }
    void foo() {}
    public static junit.framework.Test suite() { return new TestSuite(); }
    static class A { public static Test suite() { return new JUnit4TestAdapter(A.class); } }
    static class B { public static TestSuite suite() { return null; } public Test[] suite(int a) { return null; } }
    static class C { public static Test suite() { Runnable r = () -> { return; }; Object o = new Object() { Object x() { return new JUnit4TestAdapter(null); } }; return null; } }
}
interface Test1 { public void testA(); void testB(); }
enum TestE { A; public void testA() {} }
record TestR() { public void testA() {} }
@interface TestAnn { String testX(); }
class Te { public void testQ() {} public <T> T testR(T t) { return t; } Object o = new Te() { public void testZ() { } }; }

package a;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.RepeatedTest;
import org.junit.jupiter.api.TestFactory;
import org.junit.jupiter.api.TestTemplate;
import org.junit.jupiter.api.Nested;
import org.junit.jupiter.api.extension.ExtendWith;
import org.junit.jupiter.params.ParameterizedTest;
import org.assertj.core.api.SoftAssertions;
import org.assertj.core.api.junit.jupiter.SoftAssertionsExtension;
import static org.junit.jupiter.api.Assertions.*;
@ExtendWith(SoftAssertionsExtension.class)
public class JupiterTest2 {
    public void setUp() {} public void tearDown() {}
    @BeforeEach protected void b() { assert true; }
    @AfterAll static void c() { assert true; }
    @Test public void a(SoftAssertions s) { s.assertThat(1); }
    @Test protected void a1() { assertEquals(1, 2); assertEquals(1, 2, "x"); assertAll(); }
    @Test private void a2() { assertThrows(Exception.class, () -> foo()); }
    @ParameterizedTest public void a3(int x) { }
    @RepeatedTest(3) public void a4() { if (true) return; }
    @TestFactory public Object a5() { return null; }
    @TestTemplate public void testA6() { }
    public void testA7() { }
    void foo() throws Exception {}
    @Nested public class In {
        @Test public void a(SoftAssertions s) { s.assertThat(1); }
        @Nested public class In2 { @Test public void a(SoftAssertions s) { s.assertThat(1).isNull(); } }
    }
    public class NotNested { @Test public void a(SoftAssertions s) { s.assertThat(1); } }
    public static class St { @Test void a() { fail(); } }
    public interface I { @Test default void a() { } @Test void b(); }
    public static class Impl implements I { }
    public static class Sub extends Bs { }
    public abstract static class Bs { @Test void z() { assertTrue(true); } }
    public record R(int a) { @Test public void z() { } }
    public enum E { A; @Test public void z() { } }
}
class PkgOnly { @Nested public class Z { } }

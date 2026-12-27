package b;
import java.util.Map; // NOPMD
import java.util.List; // NOPMD - used below
@SuppressWarnings("PMD") class Other { }
@SuppressWarnings({"PMD.SystemPrintln", "PMD.UseVarargs", "unused"}) class Sup {
  List<String> l; // NOPMD nothing
  static final String PMD = "PMD"; static final String R = "PMD.SystemPrintln";
  void a() { System.out.println(); /* NOPMD */ }
  @SuppressWarnings("PMD.SystemPrintln") void b() { System.out.println(); // NOPMD twice
    System.out.println(); // NOPMD
  }
  @SuppressWarnings({"PMD", "PMD.SystemPrintln"}) void c() { System.out.println(); }
  @SuppressWarnings({"all", "PMD.SystemPrintln"}) void d() { System.out.println(); }
  @SuppressWarnings({"all", "PMD"}) void e() { System.out.println(); }
  @SuppressWarnings({"PMD.SystemPrintln", "PMD.SystemPrintln"}) void f() { System.out.println(); }
  @SuppressWarnings({"PMD.SystemPrintln", "all"}) void g() { }
  @SuppressWarnings("PMD.Nope") void h() { }
  @SuppressWarnings({"PMD.Nope", "rawtypes"}) void i() { }
  @SuppressWarnings({"PMD.Nope", "PMD.Nope2"}) void j() { }
  @SuppressWarnings("unused") private int k;
  @SuppressWarnings("unused") private int k1 = 1, k2;
  @SuppressWarnings("unused") int k3; int useK3() { return k3; }
  @SuppressWarnings("unused") Runnable k4 = () -> { int z = 1; }; Runnable useK4() { return k4; }
  @SuppressWarnings({"unused", "PMD.UnusedPrivateField"}) private int k5;
  @SuppressWarnings({"unused", "PMD"}) private int k6;
  @SuppressWarnings({"unused", "rawtypes"}) int k7; int useK7() { return k7; }
  @SuppressWarnings({"unused", "all"}) private int k8;
  @SuppressWarnings("unused") void m(int p) { int q = 2; }
  @SuppressWarnings("unused") void n() { }
  @SuppressWarnings(R) void o() { System.out.println(); }
  @SuppressWarnings(Sup.PMD + "." + "SystemPrintln") void o2() { System.out.println(); }
  @SuppressWarnings("PMD" + ".SystemPrintln") void o3() { System.out.println(); }
  @SuppressWarnings(("PMD.SystemPrintln")) void o4() { }
  @SuppressWarnings(value = {("PMD.SystemPrintln"), "PMD." + "Foo", "x"}) void o5() { }
  @SuppressWarnings({}) void o6() { }
  @SuppressWarnings("") void o7() { }
  @java.lang.SuppressWarnings("PMD.Foo") void o8() { }
  @SuppressWarnings("fallthrough") void fall(int x) { switch (x) { case 1: a(); case 2: b(); break; default: } }
  @SuppressWarnings({"fallthrough", "PMD.ImplicitSwitchFallThrough"}) void fall2(int x) { switch (x) { case 1: a(); case 2: b(); break; default: } }
  @SuppressWarnings({"fallthrough", "PMD"}) void fall3(int x) { switch (x) { case 1: a(); case 2: b(); break; default: } }
  @SuppressWarnings("fallthrough") void fall4(int x) { }
  void locals(@SuppressWarnings("PMD.X") int a, @SuppressWarnings("unused") int b) { @SuppressWarnings("unused") int c = 1; @SuppressWarnings("PMD.UnusedLocalVariable") int d = 2; @SuppressWarnings("unused") int e = 1; a(e); for (@SuppressWarnings("PMD.Y") int i = 0; ; ) { } }
  void a(int x) { }
  @SuppressWarnings("unused") private static class P1 { } P1 p1;
  @SuppressWarnings("unused") private static class P2 { }
  @SuppressWarnings("unused") private static class P3<T> { } P3<String> p3;
  @SuppressWarnings("unused") private static class P4<T> { T t; T x() { return t; } } P4<String> p4;
  @SuppressWarnings("unused") private static class P5 { int a; } P5 p5;
  @SuppressWarnings("unused") private enum P6 { } P6 p6;
  @SuppressWarnings("unused") private interface P7 { void m(); class In { } } P7 p7;
  private static class Q { @SuppressWarnings("unused") static class Q1 { } @SuppressWarnings("unused") public interface Q2 { void m(int a); } } Q.Q1 q1; Q.Q2 q2;
  void loc() { @SuppressWarnings("unused") class L { } new L(); }
  @SuppressWarnings("unused") private static class P8 { static void m() { } } void callP8() { P8.m(); }
  @SuppressWarnings("PMD.UseVarargs") void va(String[] a) { }
  @SuppressWarnings("unused") private void un() { } @SuppressWarnings("unused") private int unA() { int x = 1; return 1; }
  @SuppressWarnings("PMD.TypeNameMismatch") record Rr(@SuppressWarnings("PMD.Z") int a) { @SuppressWarnings("PMD.Q") Rr { } }
  @Foo(@SuppressWarnings("PMD.SystemPrintln")) void nested() { System.out.println(); }
}
// NOPMD here
/* NOPMD block */
/** NOPMD doc */
//NOPMD
enum E { @SuppressWarnings("PMD.A") A, @SuppressWarnings("unused") B; } // foo NOPMD bar
class Last { // NOPMD é
  String s = "// NOPMD"; void m(String[] a) { } //NOPMD	x   
}

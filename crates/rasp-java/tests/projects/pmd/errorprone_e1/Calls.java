package p;
import java.io.*; import java.math.*; import java.text.*; import java.time.*; import java.util.*;
import sun.misc.Unsafe; import sun.misc.*; import static sun.misc.Unsafe.getUnsafe; import static sun.misc.Unsafe.*; import jdk.internal.misc.VM; import jdk.internal.*; import sunny.X; import com.sun.X2;
class Calls {
  static Unsafe u;
  void a(InputStream in, FileInputStream f, String s, BigDecimal d, BigInteger bi, Duration du, Period pe, LocalDate ld, Instant ins, char c, Character cc, int i) throws Exception {
    getClass().getClassLoader(); Calls.class.getClassLoader(); this.getClass().getClassLoader().getParent(); Thread.currentThread().getContextClassLoader();
    System.exit(1); Runtime.getRuntime().exit(2); Runtime.getRuntime().halt(3); Runnable r = () -> System.exit(4);
    u.putInt(1L, 2); Unsafe.getUnsafe(); getUnsafe(); 
    in.skip(3); f.skip(3); long q = in.skip(1); for (in.skip(1); ; in.skip(2)) { break; } new BufferedInputStream(in).skip(4); Runnable w = () -> in.skip(1);
    s.trim(); s.getChars(0, 1, null, 0); String.valueOf(1); d.add(d); bi.negate(); du.plus(du); pe.plusDays(1); ld.plusDays(1); ins.plusMillis(3); Duration.ofDays(1); s.toString(); "a".concat("b"); (s).trim(); s.equals("a"); LocalDate.now(); d.add(d).add(d); s.notify(); s.hashCode();
    i++; s.length(); List.of(1); Math.abs(1); Integer.valueOf(3); new String("a").trim(); Objects.requireNonNull(s); Collections.emptyList(); s.isEmpty(); s.chars().map(x -> x); Optional.of(1).get(); 
    new SimpleDateFormat("a"); new SimpleDateFormat("a", Locale.US); new SimpleDateFormat(); new SimpleDateFormat("b") { }; new SimpleDateFormat("a", (Locale) null); DateFormat df = new java.text.SimpleDateFormat("x");
    new StringBuilder('c'); new StringBuffer('c'); new StringBuilder(c); new StringBuilder(cc); new StringBuilder(5); new StringBuilder("c"); new StringBuilder((char) 5); new StringBuilder(c + 1); new StringBuffer(('c')); new StringBuilder('c') { };
    s.toUpperCase().equals("A"); s.equals(s.toLowerCase()); s.toLowerCase().equalsIgnoreCase("a"); s.toUpperCase(Locale.US).equals("A"); (s.toUpperCase()).equals(("a")); equals(toLowerCase()); "a".equals((s.toUpperCase())); s.trim().toLowerCase().equals("a"); s.toLowerCase().trim().equals("a"); Objects.equals(s.toLowerCase(), "a"); s.toLowerCase().equals("a", "b");
  }
  String toLowerCase() { return ""; }
  public static void main(String[] args) { System.exit(1); new Object() { void q() { System.exit(2); } }; }
  Calls() { System.exit(3); } { System.exit(4); } static { System.exit(5); } int fld = 1; Runnable fr = () -> System.exit(6);
  static int main(String args) { System.exit(1); return 1; }
}
class C2 { public static void main(String... args) { System.exit(1); class L { L() { System.exit(2); } { System.exit(3); } void m() { System.exit(4); } } } }
class C3 { static void main(String[] args) { System.exit(1); } } class C4 { void main() { System.exit(1); } } class C5 { static void main() { System.exit(1); } public void main(String[] a) { System.exit(2); } }
class C6 { public static void main(final String args[]) { System.exit(1); } } class C7 { private static void main(String[] args) { System.exit(1); } } class C8 { protected static void main() { System.exit(1); } } class C9 { public static void main(Object[] args) { System.exit(1); } public static int main(String[] x) { System.exit(1); return 1; } }
interface CA { static void main(String[] args) { System.exit(1); } }

package p;
import java.util.*;
import java.io.*;
class Fields {
  int a = 0; int b = 1, c = 0, d = -0; long e = 0L; char f = 0, g = '\u0000', h = '\0'; boolean i = false, j = true, k = !true; Boolean l = false; Integer m = 0; Object n = null, o = (null); double p = 0.0, q = 0e1, r = .0; byte s = (byte) 0; int t = 1 - 1; final int u = 0; static int v = 0; static final int w = 0; int x[] = null; int[] y = null, y2[] = null; int aa = a; int bb = w; int cc = Integer.MIN_VALUE + 0; float dd = 0f; boolean ee = (false); int ff = (0); volatile @Deprecated int gg = 0; short hh = 'a' - 'a';
  Object an = new Object() { int a = 0; };
  void f() { int loc = 0; new Object() { int q = 0; }; class L { int z = 0; } }
}
interface FI { int A = 0; }
@lombok.Value class LV { int a = 0; class In { int b = 0; } }
enum FE { A; int x = 0; static Object o = null; }
record FR(int a) { static int b = 0; }
@interface FA { int x() default 0; int Y = 0; }
class Streams {
  void f(File x) throws Exception { new FileInputStream(x); new java.io.FileOutputStream(x); new FileReader(x) {}; new FileWriter("a"); new Sub(); FileInputStream a = null; Object o = (Object) new @Deprecated FileInputStream(x); new BufferedReader(new FileReader(x)); }
  static class Sub extends FileReader { Sub() throws Exception { super("x"); } }
  void g(org.apache.commons.fileupload.FileItem i, List<org.apache.commons.fileupload.FileItem> l) { i.get(); i.getString(); i.getString("x"); l.get(0); l.get(0).get(); (i).get(); i.getName(); foo(i).get(); get(i); }
  org.apache.commons.fileupload.FileItem foo(Object o) { return null; } void get(Object o) {}
}
class Cals {
  Calendar fc = Calendar.getInstance();
  Date a() { return Calendar.getInstance().getTime(); }
  long b() { return new GregorianCalendar().getTimeInMillis() + GregorianCalendar.getInstance().getTimeInMillis() + (Calendar.getInstance()).getTimeInMillis() + Calendar.getInstance(Locale.US).getTimeInMillis() + new GregorianCalendar(1, 2, 3).getTimeInMillis(); }
  Date c() { Calendar c = Calendar.getInstance(); return c.getTime(); }
  Date d() { Calendar c = Calendar.getInstance(); c.add(1, 2); return c.getTime(); }
  Date e() { Calendar c = Calendar.getInstance(); { Calendar d = c; d.setTime(null); } return c.getTime(); }
  Date f() { Calendar c = new GregorianCalendar(); Runnable r = () -> { c.getTime(); }; Runnable s = () -> c.roll(1, 2); return null; }
  Date g(Calendar c) { return c.getTime(); }
  Date h() { return fc.getTime(); }
  Object i() { Calendar c = (Calendar.getInstance()); org.joda.time.DateTime x = new org.joda.time.DateTime(Calendar.getInstance()); new org.joda.time.LocalDateTime(new GregorianCalendar(), 1); new org.joda.time.LocalDate(Calendar.getInstance()); new org.joda.time.DateTime(c); return c.getTimeInMillis(); }
}

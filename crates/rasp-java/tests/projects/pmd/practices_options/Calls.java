package a;
import java.io.*;
import java.net.*;
import java.util.*;
import java.util.concurrent.*;
import org.apache.commons.io.IOUtils;
class Calls {
  PrintStream out;
  enum E { A, B { }; boolean x(E e) { return e.equals(this) || equals(e) || this.equals(e); } }
  void a(Exception e, Throwable t, E x, Object o, byte[] bs, InputStream is, OutputStream os, File f) throws Exception {
    e.printStackTrace(); t.printStackTrace(); e.printStackTrace(System.out); new Error().printStackTrace(); new Calls().printStackTrace(); e.getCause().printStackTrace(); Runnable r = e::printStackTrace;
    System.out.println(); System.err.print(1); System.out.flush(); System.out.printf("x"); java.lang.System.out.println(); this.out.println(); out.println(); (System.out).println(); System.in.read(); PrintStream p = System.out; p.println(); System.out.append("a"); FileDescriptor.out.sync();
    x.equals(o); o.equals(x); E.A.equals(E.B); o.equals(o); Objects.equals(x, x); x.equals(null); "a".equals(x); (x).equals((o)); E.B.equals(1); x.name().equals(x.name()); new EnumMap<E, String>(E.class).equals(x);
    new InputStreamReader(is); new InputStreamReader(is, "UTF-8"); new OutputStreamWriter(os); URLEncoder.encode("x"); URLEncoder.encode("x", "y"); URLDecoder.decode("x"); new PrintStream(os); new PrintStream(os, true); new PrintStream(os, true, "x"); new PrintStream("x"); new PrintStream(f); new PrintWriter("x"); new PrintWriter(f); new PrintWriter(os); new PrintWriter(os, true); new PrintWriter(new StringWriter());
    new Scanner(is); new Scanner(f); new Scanner(f.toPath()); new Scanner("x"); new Scanner(new FileInputStream(f).getChannel()); new Formatter(); new Formatter(os); new Formatter(System.out); new Formatter("x"); new Formatter(f); new Formatter(new StringBuilder());
    new String(bs); new String(bs, 0, 1); new String(bs, "x"); new String("x"); "x".getBytes(); "x".getBytes("x"); new ByteArrayOutputStream().toString(); new ByteArrayOutputStream().toString("x"); new FileReader("x"); new FileReader(f); new FileReader(new FileDescriptor()); new FileWriter("x"); new FileWriter("x", true); new FileWriter(f); new FileWriter(f, true); new FileWriter(new FileDescriptor()); new FileReader("x") { }; new BufferedReader(new InputStreamReader(System.in));
    java.util.function.Function<InputStream, Reader> g = InputStreamReader::new; java.util.function.Function<String, byte[]> h = String::getBytes; Object z = new My(os);
  }
  static class My extends PrintStream { My(OutputStream o) { super(o); } void m() { "".getBytes(); } }
  void printStackTrace() { }
  void b(InputStream is, Closeable c, Object o, Missing m, AutoCloseable q) throws Exception {
    try { } finally { is.close(); }
    try { } finally { close(); }
    try { } finally { if (is != null) { try { is.close(); } catch (IOException e) { } } }
    try { } finally { IOUtils.closeQuietly(is); }
    try { } finally { IOUtils.closeQuietly(o); }
    try { } finally { m.close(); }
    try { } finally { Runnable r = () -> { try { is.close(); } catch (Exception e) { } }; }
    try { } catch (Exception e) { is.close(); }
    try (is) { } finally { c.close(); }
    try { } finally { q.shut(); IOUtils.shut(q); }
    try { } finally { IOUtils.closeQuietly(null, is); }
    try { } finally { (is).close(); }
    try { } finally { this.close(); }
    try { } finally { InputStream.close(); }
    try { } finally { m.closeQuietly(m); }
    try { try { } finally { is.close(); } } finally { }
    ExecutorService ex = null; try { } finally { ex.close(); }
  }
  void close() { }
  void coll() {
    Hashtable<String, String> h = new Hashtable<>(); Hashtable[] hs; Object o = Hashtable.class; java.util.Hashtable<Hashtable, Integer> j; Properties p = new Properties(); o = (Hashtable) o; boolean b = o instanceof Hashtable; Map<String, Hashtable<String, ?>> m; java.util.function.Supplier<Object> s = Hashtable::new; new Hashtable<String, String>() { };
    Vector v = new Vector(); Vector<String> w = new Vector<>(); List<String> x = new Vector<>(); Vector<?>[] vs = new Vector<?>[2]; Stack<String> st = new Stack<>(); Object q = new Vector<>(); q = new Stack(); var va = new Vector<String>(); Vector c = (new Vector()); Vector d = (Vector) new Vector(); w = new Vector<>(); q = Vector.class; Vector a1[] = {new Vector()}; Vector v9 = new Vector(new Vector()); Vector v8 = b ? new Vector() : null;
    Map<E, String> e = new HashMap<>(); e = new HashMap<E, String>(); Set<E> es = new HashSet<>(); es = new HashSet<E>(2); es = new LinkedHashSet<>(); Object r = new HashSet(); new HashMap<E, E>() { }; new HashMap<TimeUnit, E>(); Set<? super E> xs = new HashSet<>(); Map<String, E> no = new HashMap<>(); new HashSet<>(Arrays.asList(E.A)); java.util.function.Supplier<Set<E>> sup = HashSet::new; Set<Enum<?>> en = new HashSet<>(); new java.util.HashSet<Calls.E>(); foo(new HashSet<>());
  }
  void foo(Set<E> s) { }
  <T extends Enum<T>> void gen(Class<T> c) { Set<T> s = new HashSet<>(); Map<T, T> m = new HashMap<T, T>(); }
  class En implements Enumeration<String> { public boolean hasMoreElements() { return false; } public String nextElement() { return null; } }
  interface En2 extends Enumeration<String> { } interface En3 extends Hashtable2 { } abstract class V2 extends Vector<String> implements Runnable, java.util.Enumeration { }
  enum En4 implements Enumeration<Vector> { A; public boolean hasMoreElements() { return false; } public Vector nextElement() { return null; } } Enumeration<String> ano = new Enumeration<>() { public boolean hasMoreElements() { return false; } public String nextElement() { return null; } };
}

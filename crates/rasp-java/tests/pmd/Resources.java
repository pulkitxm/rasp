package t;

import java.io.*;
import java.nio.file.*;
import java.sql.*;
import java.util.*;
import java.util.function.*;
import java.util.stream.*;
import javax.servlet.http.HttpServletRequest;
import missing.AutoCloseable2;
import other.Connection;

class Resources<T extends Reader, X extends InputStream & Runnable> {
  InputStream field = new FileInputStream("a");
  { InputStream inBlock = new FileInputStream("a"); }
  static { InputStream inBlock = new FileInputStream("a"); }

  InputStream open() throws IOException { return null; }
  Resources() throws IOException { InputStream a = open(); }
  Resources(InputStream p) throws IOException { InputStream a = open(); try { a.read(); } finally { a.close(); } }

  void kinds(T typed, X both, Object o, HttpServletRequest request, missing.Holder holder) throws Exception {
    InputStream a = open();
    FileInputStream b = new FileInputStream("a");
    InputStream c = new FileInputStream("a");
    InputStream d = new BufferedInputStream(new FileInputStream("a"));
    InputStream e = null;
    InputStream f;
    var g = open();
    var h = new FileInputStream("a");
    var i = new BufferedInputStream(open());
    InputStream j = new ByteArrayInputStream(new byte[1]);
    ByteArrayOutputStream k = new ByteArrayOutputStream();
    InputStream l = new BufferedInputStream(new ByteArrayInputStream(new byte[1]));
    StringWriter m = new StringWriter();
    PrintWriter n = new PrintWriter(new StringWriter());
    PrintWriter n2 = new PrintWriter(m);
    CharArrayWriter p = new CharArrayWriter();
    StringReader q = new StringReader("x");
    Stream<String> r = Stream.of("a");
    IntStream s = IntStream.of(1);
    Stream<String> t = Files.lines(Path.of("a"));
    BaseStream<String, Stream<String>> u = r;
    java.sql.Connection v = null;
    Connection w = null;
    Connection w2 = connect();
    AutoCloseable x = null;
    AutoCloseable2 y = null;
    missing.Statement z = holder.get();
    PreparedStatement aa = null;
    ResultSet ab = v.createStatement().executeQuery("x");
    T ac = typed;
    X ad = both;
    InputStream[] ae = null;
    InputStream af[] = { new FileInputStream("a") };
    Object ag = new FileInputStream("a");
    Object ah = open();
    Closeable ai = () -> { };
    AutoCloseable aj = (AutoCloseable) o;
    InputStream ak = (InputStream) o;
    Map.Entry<String, InputStream> al = null;
    Scanner am = new Scanner(System.in);
    Scanner an = new Scanner("x");
    FileSystem ao = FileSystems.getDefault();
    FileSystem ap = Path.of("a").getFileSystem();
    BufferedReader aq = request.getReader();
    BufferedReader ar = new BufferedReader(request.getReader());
    BufferedReader as = new BufferedReader(new InputStreamReader(request.getInputStream()));
    InputStream at = new FileInputStream("a") { };
    InputStream au = true ? new FileInputStream("a") : null;
    InputStream av = System.in, aw = open(), ax = null;
    InputStream ay = field;
    InputStream az = this.field;
    java.io.InputStream ba = open();
    java.util.Scanner bb = null;
    List<InputStream> bc = null;
    final @Deprecated InputStream bd = open();
    @lombok.Cleanup InputStream be = open();
    @Cleanup InputStream bf = open();
    ObjectOutputStream bg = new ObjectOutputStream(k);
    ObjectOutputStream bh = new ObjectOutputStream(new BufferedOutputStream(k));
    Reader bi = holder.reader();
    var bj = holder.reader();
    var bk = holder;
    Supplier<InputStream> bl = null;
    missing.ResultSet bm;
    java.util.concurrent.ExecutorService bn = null;
    BaseStream<String, ?> bo = null;
    BaseStream<?, ? extends Stream<String>>[] bp = null;
    InputStream bq = (new FileInputStream("a"));
    InputStream br = (open());
    Reader bs = typed;
    InputStream bt = null; bt = new FileInputStream("a");
    InputStream bu; bu = new ByteArrayInputStream(null);
    InputStream bv = null; bv = new ByteArrayInputStream(null);
    InputStream bw; (bw) = new ByteArrayInputStream(null);
  }

  Connection connect() { return null; }

  void nested() throws Exception {
    class Local { void x() throws Exception { InputStream a = open(); } InputStream y = open(); }
    new Object() { void x() throws Exception { InputStream a = open(); } InputStream y = open(); };
    Runnable r = () -> { InputStream a = null; };
    for (InputStream a = open(); a != null; a = open()) { }
    for (InputStream a : new ArrayList<InputStream>()) { }
    for (var a : new ArrayList<InputStream>()) { }
    try { } catch (Exception e) { InputStream b = open(); }
    try (InputStream a = open(); InputStream b = new BufferedInputStream(a)) { InputStream c = open(); }
    try (var a = open()) { InputStream c = new BufferedInputStream(a); InputStream d = a; }
    InputStream z = open();
    try (z) { InputStream c = new BufferedInputStream(z); InputStream d = z; }
    InputStream y = open();
    try (InputStream x = new BufferedInputStream(y)) { }
    InputStream v = open();
    InputStream u = new BufferedInputStream(v);
    try (v) { }
    switch (1) { case 1: InputStream a = open(); break; default: }
    switch (1) { case 1 -> { InputStream a = open(); } default -> { } }
    if (true) { InputStream a = open(); }
    synchronized (this) { InputStream a = open(); }
  }

  void patterns(Object o, InputStream p) {
    if (o instanceof InputStream a) { }
    if (p instanceof FileInputStream a) { }
    if ((p) instanceof FileInputStream a) { }
    if (o instanceof final InputStream a) { }
    if (p instanceof final FileInputStream a) { }
    if (p instanceof @Deprecated FileInputStream a) { }
    if (o.toString() instanceof AutoCloseable a) { }
    if (!(p instanceof FileInputStream a)) { }
    switch (o) { case InputStream a -> { } case Reader b -> { } default -> { } }
    switch (p) { case FileInputStream a -> { } case InputStream b -> { } }
    switch (p) { case FileInputStream a: break; case InputStream b: }
    int k = switch (p) { case FileInputStream a -> 1; case InputStream b when b != null -> 2; };
    if (o instanceof Rec(InputStream a)) { }
    if (o instanceof Rec(var a)) { }
    Object q = o;
    if (q instanceof InputStream a) { }
  }
  record Rec(InputStream in) { Rec { InputStream a = null; } }
  record Rec2(InputStream in) { Rec2(InputStream in) { InputStream a = null; this.in = in; } }

  void params(InputStream p, Object o, String s, missing.Connection m, missing.Thing n) throws Exception {
    InputStream a = p;
    InputStream b = new BufferedInputStream(p);
    InputStream c = (InputStream) o;
    InputStream d = (InputStream) (o);
    InputStream e = new FileInputStream(s);
    InputStream f = new FileInputStream((String) o);
    InputStream g = wrap(p);
    InputStream h = wrap(o);
    InputStream i = true ? p : null;
    InputStream j = p != null ? p : open();
    Reader k = new InputStreamReader(new BufferedInputStream(p));
    InputStream l = wrap(s.trim());
    InputStream q = s.isEmpty() ? open() : p;
    InputStream r = new Wrap(m);
    InputStream t = new Wrap(n);
    InputStream u = new Wrap(this.field, p);
    InputStream v = o instanceof InputStream w ? w : null;
    InputStream x; x = p;
    InputStream y = a = p;
    InputStream z = wrap(() -> p);
  }
  InputStream wrap(Object o) { return null; }
  static class Wrap extends InputStream { Wrap(Object... o) { } public int read() { return 1; } }

  void closing(boolean flag) throws Exception {
    InputStream a = open(); try { a.read(); } finally { a.close(); }
    InputStream b = open(); a.read(); try { b.read(); } finally { b.close(); }
    InputStream c = open(); int n = 1; n = 2; try { c.read(); } finally { c.close(); }
    InputStream d = null; a.read(); try { d = open(); } finally { d.close(); }
    InputStream e = (InputStream) null; a.read(); try { e = open(); } finally { e.close(); }
    InputStream f = null; try { f = open(); } finally { if (f != null) f.close(); }
    InputStream g = null; try { g = open(); } finally { if (null != g) { g.close(); } }
    InputStream h = null; try { h = open(); } finally { if (flag) h.close(); }
    InputStream i = null; try { i = open(); } finally { if (Objects.nonNull(i)) i.close(); }
    InputStream j = null; try { j = open(); } finally { if (j != null && flag) j.close(); }
    InputStream k = null; try { k = open(); } finally { if (flag) if (k != null) k.close(); }
    InputStream l = null; try { l = open(); } finally { close(l); }
    InputStream m = null; try { m = open(); } finally { IOUtils.close(l, m); }
    InputStream o = null; try { o = open(); } finally { IOUtils.closeQuietly(o); }
    InputStream p = null; try { p = open(); } finally { helper(p); }
    InputStream q = null; try { q = open(); } finally { helper2(1, q); }
    InputStream r = null; try { r = open(); } finally { helper3(r); }
    InputStream s = null; try { s = open(); } finally { a.close(); }
    InputStream t = null; try { t = open(); } catch (Exception x) { t.close(); }
    InputStream u = null; u.close();
    InputStream v = null; if (flag) { try { v = open(); } finally { v.close(); } }
    InputStream w = null; try { w = open(); } finally { try { w.close(); } finally { } }
    InputStream y = null; try { y = open(); } finally { Runnable z = () -> { y.close(); }; }
    InputStream aa = null; try { aa = open(); } finally { Runnable z = () -> close(aa); }
    InputStream ab = null; try { ab = open(); } finally { (ab).close(); }
    InputStream ac = null; try { ac = open(); } finally { this.close(ac); }
    InputStream ad = null; try { ad = open(); } finally { Resources.close(ad); }
    InputStream ae = null; try { ae = open(); } finally { getCloser().close(ae); }
    InputStream af = null; try { af = open(); } finally { getCloser().close().run(af); }
    InputStream ag = null; try { ag = open(); } finally { ((Closeable) ag).close(); }
    InputStream ah = null; try { ah = open(); } finally { close((Closeable) ah); }
    InputStream ai = null; try { ai = open(); } finally { close(ai.toString()); }
    InputStream aj = null; try { aj = open(); } finally { if (aj == null) { } else aj.close(); }
    InputStream ak = null; try { ak = open(); } finally { if ((ak != null)) ak.close(); }
    InputStream al = null; try { al = open(); } finally { if (!(al == null)) al.close(); }
    InputStream am = null; try { am = open(); } finally { while (flag) am.close(); }
    InputStream an = null; try { an = open(); } finally { helper4(() -> an); }
    InputStream ao = open(); InputStream ap = open(); try { ao.read(); } finally { ao.close(); ap.close(); }
    InputStream aq = open(); ; try { aq.read(); } finally { aq.close(); }
    InputStream ar = open(); if (flag) { n = 1; } try { ar.read(); } finally { ar.close(); }
    InputStream as = open(); if (flag) { n++; } try { as.read(); } finally { as.close(); }
    InputStream at = open(); class L { int k = 1; void z() { int j = 2; } } try { at.read(); } finally { at.close(); }
    InputStream at2 = open(); class M { int k = 1; } try { at2.read(); } finally { at2.close(); }
    InputStream at3 = open(); record N(int k) { N { int z = 1; } } try { at3.read(); } finally { at3.close(); }
    InputStream at4 = open(); new Object() { void z() { int j = 2; } }; try { at4.read(); } finally { at4.close(); }
    InputStream au = open(); Runnable av = () -> { }; try { au.read(); } finally { au.close(); }
    InputStream aw = open(); helper4(() -> { int j = 1; return j; }); try { aw.read(); } finally { aw.close(); }
    InputStream ax = open(); n += 1; try { ax.read(); } finally { ax.close(); }
    InputStream ay = open(); { try { ay.read(); } finally { ay.close(); } }
    InputStream az = open(); a.read(); { try { az.read(); } finally { az.close(); } }
    InputStream ba = open(); for (int z = 0; ; ) { } try { ba.read(); } finally { ba.close(); }
    InputStream bb = open(); a.read(); try (bb) { }
    InputStream bc = open(); try (bc) { }
    InputStream bd = open(); try (InputStream z = bd) { }
    InputStream be = open(); try (InputStream z = wrap(bd = be)) { }
    InputStream bf = open(); try (InputStream z = wrap(() -> bf)) { }
    InputStream bg = open(); try { try { bg.read(); } finally { bg.close(); } } catch (Exception z) { }
    InputStream bh = open(); switch (1) { default: try { bh.read(); } finally { bh.close(); } }
    Consumer<InputStream> closer = z -> z.close();
    Consumer<InputStream> closer2; closer2 = (InputStream z) -> { z.close(); };
    Consumer<InputStream> closer3 = z -> { };
    InputStream bi = null; try { bi = open(); } finally { closer.accept(bi); }
    InputStream bj = null; try { bj = open(); } finally { closer2.accept(bj); }
    InputStream bk = null; try { bk = open(); } finally { closer3.accept(bk); }
    InputStream bl = null; try { bl = open(); } finally { helper(null); if (flag) helper(bl); }
    InputStream bm = null; try { bm = open(); } finally { helperVar(1, bm); }
    InputStream bn = null; try { bn = open(); } finally { helper((bn)); }
    InputStream bo = null; try { bo = open(); } finally { Closeable.close(bo); }
    InputStream bp = null; try { bp = open(); } finally { missing.Util.close(bp); }
    InputStream bq = null; try { bq = open(); } finally { new Object() { void z() { bq.close(); } void y() { close(bq); } }; }
    InputStream br = null; try { br = open(); } finally { bq.close(br); }
    InputStream bs = null; try { bs = open(); } finally { if (flag) { bs.read(); } bs.close(); }
  }
  static void close(Object... o) { }
  void helper(InputStream i) { i.close(); }
  void helper2(int k, InputStream i) { if (k > 1) (i).close(); }
  void helper3(InputStream i) { i.read(); }
  void helper4(Supplier<Object> i) { }
  void helperVar(int k, InputStream... i) { }
  Closer getCloser() { return null; }
  interface Closer { void close(Object o); Closer close(); void run(Object o); }

  InputStream returned(boolean flag) throws Exception {
    InputStream a = open(); if (flag) return a;
    InputStream b = open(); if (flag) return (b);
    InputStream c = open(); if (flag) return new BufferedInputStream(c);
    InputStream d = open(); if (flag) return wrap(d.toString());
    InputStream e = open(); if (flag) return flag ? e : null;
    InputStream f = open(); if (flag) return (InputStream) f;
    InputStream g = open(); Supplier<Object> h = () -> { return g; };
    InputStream i = open(); Supplier<Object> j = () -> i;
    InputStream k = open(); if (flag) return wrap(() -> k);
    InputStream l = open(); Supplier<Object> m = () -> { return (Runnable) () -> wrap(l); };
    InputStream n = open(); if (flag) return new InputStream() { public int read() { return n == null ? 1 : 2; } };
    InputStream o = open(); if (flag) { return wrap(new Object() { Object z = o; }); }
    { InputStream p = open(); if (flag) return p; }
    InputStream q = open(); if (flag) return q = null;
    InputStream r = open(); class L { Object x() { return r; } }
    InputStream s = open(); if (flag) return wrap(s == null);
    InputStream t = open(); if (flag) return switch (1) { default -> { wrap(t); yield null; } };
    InputStream u = open(); if (flag) return switch (1) { default -> { u.read(); yield null; } };
    InputStream v = open(); if (flag) return switch (1) { default -> { InputStream w = open(); wrap(w); yield null; } };
    if (flag) return switch (1) { default -> { InputStream w = null; Object z = wrap(w); if (flag) { return w; } yield null; } };
    return null;
  }

  void reassigned(boolean flag, InputStream p) throws Exception {
    InputStream a = open(); try { a = open(); } finally { a.close(); }
    InputStream b = null; try { b = open(); b = open(); } finally { b.close(); }
    InputStream c = open(); try { c.close(); c = open(); } finally { c.close(); }
    InputStream d = open(); try { c.close(); d = open(); } finally { d.close(); }
    InputStream e = open(); try { e = new BufferedInputStream(e); } finally { e.close(); }
    InputStream f; try { f = open(); f = open(); f = open(); } finally { f.close(); }
    InputStream g = null; try { if (flag) { g = open(); g = open(); } } finally { g.close(); }
    InputStream h = open(); try { if (h == null) { h = open(); } } finally { h.close(); }
    InputStream i = open(); try { if (h == null) { i = open(); } } finally { i.close(); }
    InputStream j = open(); try { if (j != null) { j = open(); } } finally { j.close(); }
    InputStream k = open(); try { if (null == k) { k = open(); } } finally { k.close(); }
    InputStream l = open(); try { if (l == null) l = open(); } finally { l.close(); }
    InputStream m = open(); try { if (!(m == null)) { m = open(); } } finally { m.close(); }
    InputStream n = open(); try { if (m == null || n == null) { n = open(); } } finally { n.close(); }
    InputStream o = open(); try { a.read(); if ((o = open()) == null) { } } finally { o.close(); }
    InputStream q = open(); try { Runnable z = () -> { q = open(); }; } finally { q.close(); }
    InputStream r = open(); try { r.read(); r = open(); } finally { r.close(); }
    InputStream s = p; s = open();
    InputStream t = p; t = p; t = open();
    InputStream u = open(); try { close(u); u = open(); } finally { u.close(); }
    InputStream v = open(); try { flag = v == (v = open()); } finally { v.close(); }
    InputStream w = open(); try { (w) = (open()); } finally { w.close(); }
    InputStream x = open(); try { for (x = open(); ; x = open()) { } } finally { x.close(); }
    InputStream y = open(); try { switch (1) { case 1 -> y = open(); default -> { } } } finally { y.close(); }
    InputStream z = null, aa = open(); try { z = open(); aa = open(); } finally { z.close(); aa.close(); }
    InputStream ab = open(); try { ab += open(); } finally { ab.close(); }
    InputStream ac = open(); try { if (flag) ac = open(); else ac = null; } finally { ac.close(); }
    InputStream ad = (InputStream) null; try { ad = open(); } finally { ad.close(); }
    InputStream ae = open(); try { ae = wrap(() -> ae); } finally { ae.close(); }
    InputStream af = open(); if (flag) { return; } af = open();
    ByteArrayInputStream ag = new ByteArrayInputStream(null); ag = new ByteArrayInputStream(null);
    InputStream ah = new ByteArrayInputStream(null); ah = open(); ah = open();
    try (InputStream ai = open()) { InputStream aj = new BufferedInputStream(ai); aj = open(); }
    if (flag) { InputStream ak = open(); try { ak = open(); } finally { ak.close(); } }
    var al = open(); try { al = open(); } finally { al.close(); }
  }
  abstract static class Abs { abstract void x(InputStream a); }
  enum En { A { void x() throws Exception { InputStream a = new FileInputStream("a"); } }; void y() { AutoCloseable a = null; } }
  interface Inter { default void y() { AutoCloseable a = null; } }
}

package t;

import java.io.*;
import java.nio.charset.Charset;
import java.security.MessageDigest;
import java.util.*;
import missing.Thing;

class Preferred extends ArrayList<String> {
  static final String CONST = "const";
  static final String JOINED = "a" + 1;
  static String loose = "loose";
  final String own = "own";
  static final String UTF = "UTF-8";
  Thing thing;
  E e;

  void literals(String p, Object o, StringBuilder b, Thing t, CharSequence c, Comparator<String> k) {
    p.equals("x");
    "x".equals(p);
    "x".equals("y");
    p.equals(CONST);
    p.equals(Preferred.CONST);
    CONST.equals("x");
    CONST.equals(p);
    p.equals(JOINED);
    p.equals(loose);
    p.equals(own);
    own.equals("x");
    loose.equals("x");
    p.equals("a" + "b");
    p.equals("a" + p);
    p.equals(("x"));
    (p).equals("x");
    p.equals((String) "x");
    p.equals((Object) "x");
    p.equals(true ? "a" : "b");
    p.equals('c');
    p.equals(1);
    p.equals("""
        block""");
    o.equals("x");
    b.equals("x");
    t.equals("x");
    t.name().equals("x");
    unknown.equals("x");
    equals("x");
    this.equals("x");
    super.equals("x");
    p.equalsIgnoreCase("x");
    p.compareTo("x");
    p.compareToIgnoreCase("x");
    p.contentEquals("x");
    p.contentEquals(new StringBuffer("x"));
    b.compareTo(b);
    t.equalsIgnoreCase("x");
    t.compareTo("x");
    k.compare(p, "x");
    p.trim().equals("x");
    p.startsWith("x");
    Objects.equals(p, "x");
    e.equals("x");
    e.equals(e);
    final String local = "local";
    p.equals(local);
    local.equals("x");
    String text = "text";
    p.equals(text);
    p.equals(Other.NAME);
    p.equals(t.NAME);
    p.equals(File.separator);
    p.equals("x", "y");
    E.valueOf("a").equals("x");
    String.valueOf(1).equals("x");
    new Preferred().equals("x");
    p.toString().toString().equals("x");
  }
  static class Other { static final String NAME = "name"; static final String LAZY = "x".trim(); }
  static class E { boolean equals(String s) { return true; } }

  void sizes(List<String> l, Map<String, String> m, Thing t, Set<String> s, Iterable<String> i, Deque<String> d) {
    boolean v = l.size() == 0 || l.size() != 0 || 0 == l.size() || 0 != l.size();
    v = l.size() > 0;
    v = l.size() < 1;
    v = l.size() >= 1;
    v = l.size() <= 0;
    v = l.size() > 1;
    v = l.size() < 0;
    v = l.size() >= 0;
    v = l.size() <= 1;
    v = 0 < l.size();
    v = 1 > l.size();
    v = 1 <= l.size();
    v = 0 >= l.size();
    v = 1 < l.size();
    v = 0 > l.size();
    v = 0 <= l.size();
    v = 1 >= l.size();
    v = l.size() == 0L;
    v = l.size() == 0x0;
    v = l.size() == 00;
    v = l.size() == 4294967296L;
    v = l.size() == 0.0;
    v = l.size() == '\0';
    v = l.size() == -0;
    v = l.size() == 1;
    v = (l.size()) == (0);
    v = (l).size() == 0;
    v = m.size() == 0;
    v = m.keySet().size() == 0;
    v = s.size() == 0;
    v = d.size() > 0;
    v = t.size() == 0;
    v = size() == 0;
    v = this.size() == 0;
    v = super.size() == 0;
    v = l.size() + 0 == 0;
    v = l.size() - 0 > 1;
    v = 0 == l.size() - 1;
    v = l.stream().count() == 0;
    v = new ArrayList<String>().size() == 0;
    v = new Preferred().size() == 0;
    v = l.size() == 0 == v;
    assert l.size() > 0;
    while (l.size() > 0) l.remove(0);
    int k = l.size();
    switch (l.size()) { case 0: break; default: }
    v = ((Collection<?>) t).size() == 0;
    v = Preferred.this.size() == 0;
    v = unknown.size() == 0;
  }

  void charsets(String p, InputStream in, OutputStream out, byte[] b, File f, Thing t) throws Exception {
    Charset.forName("UTF-8");
    Charset.forName("utf-8");
    Charset.forName("US-ASCII");
    Charset.forName("ISO-8859-1");
    Charset.forName("UTF-16");
    Charset.forName("UTF-16BE");
    Charset.forName("UTF-16LE");
    Charset.forName("UTF-32");
    Charset.forName("UTF-32BE");
    Charset.forName("UTF8");
    Charset.forName("windows-1252");
    Charset.forName(UTF);
    Charset.forName(p);
    Charset.forName("UTF-" + 8);
    Charset.forName("UTF-8", null);
    java.nio.charset.Charset.forName(("UTF-8"));
    Charset.isSupported("UTF-8");
    p.getBytes("UTF-8");
    p.getBytes(UTF);
    p.getBytes("latin1");
    p.equals("UTF-8");
    p.concat("UTF-8");
    new String(b, "UTF-8");
    new String(b, 0, 1, "UTF-8");
    new String("UTF-8");
    new InputStreamReader(in, "UTF-8");
    new InputStreamReader(in, "UTF-8") { };
    new OutputStreamWriter(out, "UTF-8");
    new PrintStream(out, true, "UTF-8");
    new PrintWriter(f, "UTF-8");
    new PrintWriter("UTF-8");
    new PrintWriter("UTF-8", "UTF-8");
    new Scanner(in, "UTF-8");
    new Scanner(f, "UTF-8");
    new Formatter(f, "UTF-8", null);
    new Thing("UTF-8");
    t.read("UTF-8");
    new Reader1(in, "UTF-8");
    new Reader2(in, "UTF-8");
    new Reader1("UTF-8", in);
    read(1, "UTF-8");
    read(2L, "UTF-8");
    Preferred.read("UTF-8", "a");
    hidden("UTF-8");
    new Sub().shown("UTF-8");
    many("a", "UTF-8");
    many("UTF-8");
    new ByteArrayOutputStream().toString("UTF-8");
    java.net.URLEncoder.encode(p, "UTF-8");
    java.net.URLDecoder.decode("UTF-8", "UTF-8");
    new ArrayList<String>().add("UTF-8");
    generic("UTF-8", p);
  }
  public static void read(int i, String s) { }
  public static void read(int i, Charset s) { }
  public static void read(long i, String s) { }
  public static void read(String s, String t) { }
  public static void read(Charset s, String t) { }
  void hidden(String s) { }
  void hidden(Charset s) { }
  public void many(String a, String... s) { }
  public void many(String a, Charset... s) { }
  public void many(Charset a, String... s) { }
  public <T> void generic(String a, T t) { }
  public <T> void generic(Charset a, T t) { }
  static class Super { public void shown(Charset s) { } }
  static class Sub extends Super { public void shown(String s) { } }
  static class Reader1 {
    Reader1(InputStream in, String s) { }
    public Reader1(InputStream in, Charset s) { this(in, "UTF-8"); }
  }
  static class Reader2 {
    Reader2(InputStream in, String s) { }
    Reader2(InputStream in, Charset s) { }
  }
  enum Reader3 {
    A("UTF-8"), B("UTF-8") { };
    Reader3(String s) { }
    public Reader3(Charset s) { }
  }

  void wrappers(int i, boolean b, String p, Boolean q) {
    new Integer(1);
    new Long(1);
    new Double(1);
    new Float(1);
    new Short((short) 1);
    new Byte((byte) 1);
    new Character('c');
    new java.lang.Integer("1");
    new Boolean(true);
    new Boolean(false);
    new Boolean((true));
    new Boolean("true");
    new Boolean("false");
    new Boolean("TRUE");
    new Boolean("yes");
    new Boolean(b);
    new Boolean(!b);
    new Boolean();
    new Boolean(true, false);
    Boolean.valueOf(true);
    Boolean.valueOf(false);
    Boolean.valueOf("true");
    Boolean.valueOf("false");
    Boolean.valueOf("no");
    Boolean.valueOf("""
        true""");
    Boolean.valueOf(b);
    Boolean.valueOf(p);
    Boolean.valueOf(CONST);
    Boolean.valueOf(!true);
    q.valueOf(true);
    Boolean.valueOf(unknown);
    Integer.valueOf(1);
    Object cells = new Integer[3];
    new other.Integer(1);
    java.util.function.Function<String, Integer> f = Integer::new;
    new Object().equals(new Integer(i));
    new BooleanLike(true);
    String.valueOf(true);
  }
  static class BooleanLike { BooleanLike(boolean b) { } }

  StringBuilder sb1;
  private static final StringBuffer sb2 = new StringBuffer(), sb3;
  java.lang.StringBuilder sb4;
  StringBuilder[] sb5;
  StringBuilder sb6[];
  List<StringBuilder> sb7;
  @Deprecated StringBuilder sb8;
  missing.StringBuilder sb9;
  MessageDigest md1, md2;
  private java.security.MessageDigest md3;
  @Deprecated @SuppressWarnings("x") public MessageDigest md4 = null;
  MessageDigest[] md5;
  java.lang.@Deprecated StringBuilder sb10;
  public @Deprecated StringBuilder sb11;
  interface Holder { StringBuilder SB = null; MessageDigest MD = null; }
  record Rec(StringBuilder sb) { static StringBuilder inner; }
  void locals(StringBuilder p) { StringBuilder s; MessageDigest m; }
  static class Digest extends MessageDigest { Digest d; }
  <T extends StringBuilder> void generic2() { class L { T t; StringBuilder u; } }
  static class Gen<T extends MessageDigest> { T t; }
}

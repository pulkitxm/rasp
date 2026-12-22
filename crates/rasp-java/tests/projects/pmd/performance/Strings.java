package p;
import java.util.*;
class Strings {
  static final String E = "";
  final String e2 = ("");
  String notFinal = "";
  static final String T = """
      """;
  @SuppressWarnings("" + "x") int z;
  void a(String s, char[] cs, byte[] bs, Unknown u, Object o) {
    String a = new String();
    String b = new String("x");
    String c = new String(cs), d = new String(bs), e = new String(u), f = new java.lang.String(s), g = new String(cs, 0, 1);
    String h = (new String("y")).toString();
    s.toString(); "x".toString(); o.toString(); (s + 1).toString();
    s = "" + 1; s = 1 + ("") + 2; s = E + 1 + e2; s = notFinal + 2; s = T + 1; s = """
      """ + 1;
    s = "a" + String.valueOf(1); s = String.valueOf(1) + String.valueOf(2); s = String.valueOf(s) + 1; s = 1 + String.valueOf(cs);
    s = "a" + (String.valueOf(1)) + (String.valueOf(o)); s = o + String.valueOf(o); s = "a" + String.valueOf(null + "x");
    s += String.valueOf(1); foo("a" + String.valueOf(bs) + valueOf(1)); s = String.valueOf(1) + "b";
    s.indexOf("a"); s.indexOf("ab"); s.lastIndexOf(("a"), 2); s.indexOf("\n"); s.indexOf("\u0041"); s.indexOf("😀"); s.indexOf(""); s.indexOf('c'); new StringBuilder().indexOf("a"); (s).indexOf("a");
    if (s.trim().length() == 0 || 0 == s.trim().length() || s.trim().length() > 0 || s.strip().length() < 1 || 1 > s.trim().length() || s.trim().length() >= 1 || s.trim().length() >= 0) return;
    boolean q = s.trim().length() == 0L | s.trim().isEmpty() | s.strip().isBlank() | s.trim().length() == 1 | 0 < s.trim().length() | 1 <= s.trim().length() | s.trim().length() <= 0 | (s.trim().length()) != (0) | s.trim().length() == 0x0 | s.trim().length() == -0;
    int l = s.trim().length(); u.trim().isEmpty(); s.stripLeading().isEmpty(); u.name().trim().isEmpty();
  }
  static String valueOf(int i) { return null; }
  void foo(String s) {}
  void b(StringBuilder sb, StringBuffer sf, CharSequence cs, Object o, Appendable ap, String s) {
    final String none = "";
    sb.append("a"); sb.append(("b")); sf.append("\t").append("ab").append('c'); sb.append("a", 0, 1); ap.append("a"); sb.insert(0, "a");
    new StringBuilder("a").append("b"); new StringBuilder().append("""
      a""");
    sb.append("a" + s); sb.append(("a" + s)); sb.append(1 + 2); sb.append("a" + "b"); sb.append("a" + none); sb.append("a" + 1 + 'c'); new StringBuffer("a" + s) {}; new StringBuilder(s + s.length()); sb.append(s + "a", 0, 1);
    sb.append("a" + (s == null)); sb.append(s == null ? "a" + s : "b"); 
    sb.toString().length(); (sf.toString()).length(); cs.toString().length(); s.toString().length(); o.toString().length(); sb.toString().equals(""); sb.toString().equals(E); sb.toString().equals(none); cs.toString().equals(""); sb.toString().equals(s); sb.toString().equals(notFinal); "".equals(sb.toString()); sb.toString().equals("a"); sb.toString().isEmpty();
    new StringBuilder().toString().length(); sb.append(1).toString().equals((""));
  }
}
interface I { String E = ""; String F = E + 1; }
enum En { A("" + 1), B(""); En(String s) {} }
record Rec(String s) { static final String X = ""; String m() { return X + s; } }

package p;
class Lit {
  static final String A = "/sdcard/x", B = "/SDCARD", C = "a/sdcard", D = "/sdcard", T = """
      /sdcard""";
  long l1 = 5l, l2 = 5L, l3 = 0x1l, l4 = -5l, l5 = - 7l, l6 = (8l), l7 = -(9l), l8 = 1_0l; double d = 1d;
  @SuppressWarnings("hello") void a() { x("hello", "hello", "hel" + "hello"); x("ab", "ab", "ab", "ab"); }
  void x(String... s) { s("a'b\n\u00e9\"", "a'b\n\u00e9\"", "a'b\n\u00e9\"", "a'b\n\u00e9\""); s("\0\177x", "\0\177x", "\0\177x", "\0\177x"); }
  void s(String... s) { s("é\\t", "é\\t", "é\\t", "\u00e9\\t"); s("""
     hey "you" there""", """
     hey "you" there""", """
     hey "you" there""", """
     hey "you" there"""); }
  void t() { s("a\tb", "a\tb", "a\tb", "a\tb", "/*c*/", "/*c*/", "/*c*/", "/*c*/", "😀", "😀", "😀", "😀", "😀x", "😀x", "😀x", "😀x"); }
  int g(int i, long q, String z, char c, double dd, boolean bb) {
    if (i == 5) return 1; if (i == -1) return 1; if (i == 0) return 2; if (i == -5) return 1; if (i == (5)) return 1; if ((i == 7)) return 1;
    if (i + 1 > 2 && i < 9) return 1; if (5 < 6) return 1; if (5.0 == dd || 6f == dd) return 1; if (c == 'x') return 1; if (z == "abc") return 1;
    if ("abc".equals(z)) return 1; if (z.equals("abc")) return 1; if ("abc".length() == 4) return 1; if (g(5, 6, "", 'c', 1.0, bb)) return 1;
    if (g(1)[3]) return 1; if (new boolean[]{true, false}[1]) return 1; if (i == 0L) return 1; if (i == 0x0) return 1; if (i == 1 + 2) return 1;
    if (bb ? true : i == 3) return 1; if (true) return 1; if (null == z) return 1; if (!(i == 4)) return 1; if (z instanceof String) return 1;
    if (i == +5) return 1; if (i == ~5) return 1; if (dd == -5.0) return 1; if (i == 1_0) return 1; if ((Object) 5 == z) return 1; if (bb = i == 5) return 1;
    if (i < 0) { if (i > 100) return 1; } else if (i == 42) return 1; while (i == 3) i++; if (((5)) == i) return 1; if ("a" + 1 == z) return 1;
    if (switch (i) { case 1 -> true; case 2 -> i == 3; default -> false; }) return 1; if (() -> 5 == 5) return 1; if ("""
        abc""" == z) return 1; if (z.charAt(3) == 'c') return 1; if (- 5 == i) return 1;
    return 0; } boolean[] g(int i) { return null; }
}

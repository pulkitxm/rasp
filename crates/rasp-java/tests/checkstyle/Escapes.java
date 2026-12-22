package a;

class Text {
  String a = "a	b", a2 = "a b ";
  char c = '	';
  String d = """
      a	b
      c d
      """;
  String e = "\u0009 \u0008 \u000c \u0027 \u0020";
  String e1 = "x \\u0009";
  String e2 = "\012";
  String e3 = "\134";
  String e4 = "\10";
  String e5 = "\010 \011 \014 \015 \040 \042 \047";
  String e6 = "\12";
  char f = '\u0009';
  char f2 = '\u005c\u005c';
  char f3 = '\47';
  char f4 = '\047';
  String g = """
      \u0020 \012
      """;
  String h = "\u03bcs";
  String h1 = "\u03bcs"; // greek
  String h2 = "\u03bcs"; /* greek */
  String h3 = "\ufeff";
  String h4 = "\ufeff \u03bc";
  String h5 = "\u0000 \u001f \u007f \u0080 \u009f \u00a0 \u00ad";
  String h6 = "\u0000 \u03bc";
  String h7 = "\u200b\u200c\u200d\u200e\u200f\u2028\u2029\u202a\u202e\u2060\u2064\u206a\u206f\u3000";
  String h8 = "\u0041";
  String h9 = "\uuu0041";
  String i = "\uD83D\uDE00";
  String i1 = "a\\u03bc";
  String i2 = """
      \u03bc
      """;
  String i3 = "\u03bcs" + // greek
      "a";
  String i4 = "\u03bcs" // greek
      + "a";
  String i5 = f("\u03bcs", 1); // greek
  // before
  String i6 = "\u03bcs";
  char i7 = '\u03bc';
  String i8 = "\ufff9\ufffa\ufffb\ufffc\ufffd\ufffe\uffff";
  String i9 = "\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u202f\u205f\u1680\u180e";
  long j = 1l;
  long j1 = 1L + 0x1l + 07l + 0b1l + 1_0l;
  int j2 = 0xfl;
  String k = "\s \0 \377";
  String k1 = "\u0020\u03bc";
  String k2 = "\ue000\uf8ff";
  String k3 = "\u0600\u06dd\u070f\u061c";
  String k4 = "\u2066\u2067\u2068\u2069";
  String k5 = "\u00a0\u00ad\u034f\u115f\u1160\u17b4\u17b5\u180b\u3164\uffa0\ufe00";
  String l1 = "\\u0041\u0080";
  String l2 = "\\u0009\u0080";
  String l3 = "\uu00a0";
  String l4 = "\uu0080";
}

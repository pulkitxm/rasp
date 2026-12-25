class RepeatedCrlf {
  String a = """
      one
      two""";
  String b = """
        one
        two""";
  String c = "x";
  String d = """
      x""";
  String e = "x";
  String f = """
      """;
  String g = """
      """;
  String h = """
      a\tb
      """;
  String i = """
      a\tb
      """;
  String j = "a\tb\n";
  String k = """
      "x\"
      """; String l = """
      "x\"
      """;
  String m = """
      """ + "";
  @SuppressWarnings("""
      z""") int n;
  @SuppressWarnings("""
      z""") int o;
  String p = """
      q
        """;
  String r = """
      q
        """;
  String s = """
      long \
      line
    """;
  String u = """
        long \
        line
      """;
  String v = "  long \\\n  line\n";
  String w = """
      kept
    """;
  String x = """
      kept
      """;
  String y = """
	ten  	
	""";
  String z = """
    ten 
    """;
}

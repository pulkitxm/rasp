class U {
  void a() { final String fin = "abcd";
    StringBuilder a = new StringBuilder(0); a.append("abc".trim());
    StringBuilder b = new StringBuilder(0); b.append(fin + (fin + 1));
    StringBuilder c = new StringBuilder(0); c.append(-5);
    StringBuilder d = new StringBuilder(0); d.append(1L);
    StringBuilder e = new StringBuilder(0); e.append(0x10);
    StringBuilder f = new StringBuilder(0); f.append(1e10);
    StringBuilder g = new StringBuilder(0); g.append("\u0041\n");
    StringBuilder h = new StringBuilder(0); h.append(1e-5); h.append(1.0f); h.append(1f/3);
    StringBuilder i = new StringBuilder(0); i.append(fin + fin);
    StringBuilder j = new StringBuilder(0); j.append(fin + 1);
    StringBuilder k = new StringBuilder(0); k.append("x" + (1 + 2));
    StringBuilder l = new StringBuilder(0); l.append("x" + ("abcdefg" == "bcd"));
  } }

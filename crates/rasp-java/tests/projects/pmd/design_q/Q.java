class Q { int c; boolean b, d; Q m(Object... o) { return this; } int[] a; Q q; int n(int x) { return x; }
 void a1() { m(b ? 1 : 2).m(b && d).m(d ? b ? 1 : 2 : 3, b || d ? 4 : 5).q.a[b ? 1 : 0]++; }
 int a2() { return b ? 1 : d ? 2 : (b && d ? 3 : (b || d) ? 4 : !b ? 5 : 6); }
 void a3() { x: if (b) { c++; break x; } else if (b && d) { if (d) return; c--; } else if (b ? d : b) { break x; } else if (d) c++; c = 1; }
 void a4() { if (b) c++; else if (d || b) throw new RuntimeException(); else if (b && d || b) c--; else { if (b) return; c = 2; } if (d) c = 3; }
 void a5() { while (b) { if (b) break; else if (d) continue; else if (b && d) c++; } if ((b ? d : b) && m(d ? 1 : 2).b) c++; }
 boolean a6() { if (!(b ? !d : d || b)) return m(b ? d : b).d; else if (n(b ? 1 : 2) > 1) return d && b; return switch (c) { case 1 -> b ? d : b; default -> b && d; }; }
 void a7() { boolean z = (b ? b && d : d || b) ? m().b : m(switch (c) { case 1 -> 2; case 2, 3 -> 4; default -> { if (b) yield 1; yield 2; } }).m(b && d).d; new Q().m(b || d).a[n(d ? 1 : 2)] = b ? 1 : 2; }
 void a8() { Runnable r = () -> { if (b) c++; else if (d) c--; }; if (b) if (d) c++; else c--; else if (b) c++; else ; do { if (b) continue; else if (d) break; } while (b ? d : b); for (;;) { if (b) break; else if (d) return; } }
}

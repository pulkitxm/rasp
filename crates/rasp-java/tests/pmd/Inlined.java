package p;

import java.util.function.Supplier;

class Inlined {
    int field;

    int a() { int x = 1; return x; }
    int b() { int x = 1; x = 2; return x; }
    int c() { int x; x = 1; return x; }
    int d() { final int x = field + 1; return x; }
    int e() { int x = 1; field = 2; return x; }
    int f() { int x = 1; return (x); }
    int g() { int x = 1; return x + 1; }
    int h() { int x = 1, y = 2; return y; }
    int i() { int x = 1, y = 2; return x; }
    int j() { int x = 1, y = x; return y; }
    int k() { int x[] = {1}; return x[0]; }
    int[] l() { int[] x = {1}; return x; }
    int[] m() { int[] x = new int[] {1}; return x; }
    void n() throws Exception { Exception x = new Exception(); throw x; }
    void o() throws Exception { Exception x = null; throw x; }
    void p() { RuntimeException x = null; if (x == null) { throw x; } }
    int q() { @Deprecated int x = 1; return x; }
    int r() { @SuppressWarnings("unchecked") int x = 1; return x; }
    int s(int k) { switch (k) { case 1: int x = 1; return x; default: return 2; } }
    Supplier<Integer> t() { return () -> { int x = 1; return x; }; }
    int u() { { int x = 1; return x; } }
    int v() { if (field > 1) { int x = 1; return x; } else { return 1; } }
    int w() { var x = 1; return x; }
    int y() { int x = 1; ; return x; }
    int z() { int x = 1; /* a */ return x; }
    int aa() { int field = 1; return this.field; }
    Object ab() { Object x = new Object() { Object o = null; }; return x; }
    Object ac() { Object x = switch (1) { case 1: int y = 1; yield y; default: yield 2; }; return x; }
    long ad() { int x = 1; return x; }
    int ae() { int x = 1; lab: return x; }
    int af() { try { int x = 1; return x; } finally { } }
    Supplier<Integer> ag() { Supplier<Integer> x = () -> 1; return x; }
    int ah() { int x = 1; return x++; }
    int ai() { int x = 1; return field; }
    synchronized int aj() { synchronized (this) { int x = 1; return x; } }
}

package p;

import java.util.*;

class Overriding extends Base {
    public void a() { super.a(); }
    public void b(int i) { super.b(i); }
    public void c(int i, int j) { super.c(j, i); }
    public int d() { return super.d(); }
    public int e(int i) { return super.e(i + 1); }
    public void f(int i) { super.f(1); }
    protected void a2() { super.a2(); }
    public void a3() { super.a3(); }
    @Override public void a4() { super.a4(); }
    @Deprecated public void a5() { super.a5(); }
    @SuppressWarnings("x") public void a6() { super.a6(); }
    public final void a7() { super.a7(); }
    public synchronized void a8() { super.a8(); }
    public void a9() { this.a9(); }
    public void a10() { super.a(); }
    public void a11() { }
    public void a12() { super.a12(); super.a12(); }
    public void a13() { { super.a13(); } }
    public Object clone() throws CloneNotSupportedException { return super.clone(); }
    public String toString() { return super.toString(); }
    public int hashCode() { return (super.hashCode()); }
    public boolean equals(Object o) { return super.equals(o); }
    protected void finalize() throws Throwable { super.finalize(); }
    public void unk() { super.unk(); }
    public void throwing() { super.throwing(); }
    public String covariant() { return super.covariant(); }
    public <T> void gen(T t) { super.gen(t); }
    public void var(int... i) { super.var(i); }
    public void list(List<String> l) { super.list(l); }
    public void ov(int i) { super.ov(i); }
    public strictfp void a14() { super.a14(); }
    public void a15() { return; }
    public void a16() { if (true) { super.a16(); } }
    public void a17() { super.a17(); /* why */ }
    /** Doc. */
    public void a18() { super.a18(); }
    static class In extends java.util.ArrayList<String> {
        public int size() { return super.size(); }
        public boolean add(String s) { return super.add(s); }
        protected void removeRange(int a, int b) { super.removeRange(a, b); }
    }
}
interface Face { default void dd() { } default int ee(int i) { return i; } }
interface Face2 extends Face { default void dd() { Face.super.dd(); } }
class Imp implements Face { public void dd() { Face.super.dd(); } public int ee(int i) { return Face.super.ee(i); } }
class Base {
    public void a() { }
    public void b(int i) { }
    public void c(int i, int j) { }
    public int d() { return 1; }
    public int e(int i) { return 1; }
    public void f(int i) { }
    protected void a2() { }
    protected void a3() { }
    public void a4() { }
    public void a5() { }
    public void a6() { }
    public void a7() { }
    public void a8() { }
    public void a9() { }
    public void a12() { }
    public void a13() { }
    public void a14() { }
    public void a16() { }
    public void a17() { }
    public void a18() { }
    public void throwing() throws RuntimeException { }
    public Object covariant() { return null; }
    public <T> void gen(T t) { }
    public void var(int... i) { }
    public void list(List<String> l) { }
    public void ov(long i) { }
}

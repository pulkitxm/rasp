package p;

import java.io.*;
import java.util.*;
import java.util.function.*;

class Unused {
    private int never;
    private int assigned;
    private int read;
    private int incremented;
    private int used = 1;
    private int a, b = a;
    private static final long serialVersionUID = 1L;
    private static final ObjectStreamField[] serialPersistentFields = {};
    private static int st;
    private final int IDENT = 1;
    @Deprecated private int annotated;
    @SuppressWarnings("x") private int suppressed;
    @SuppressWarnings("unused") private int silenced;
    @lombok.Getter private int got;
    private int viaThis;
    private int viaOther;
    private int compound;
    private int shadowed;
    private int inLambda;
    private int[] array;
    private int[] arrayRead;
    private Runnable run = () -> { };
    private String unusedToo = "x", usedToo = "y";
    int packaged;

    Unused(int param) { assigned = param; }
    Unused(String unusedParam) { }
    private Unused(int one, int two) { }

    void m() {
        System.out.println(read);
        incremented++;
        System.out.println(compound += 1);
        this.viaThis = 1;
        new Unused(1).viaOther = 2;
        int shadowed = 1;
        System.out.println(shadowed);
        Runnable r = () -> System.out.println(inLambda);
        array[0] = 1;
        arrayRead = new int[arrayRead.length];
        System.out.println(usedToo);
        int x;
        int y = 1;
        int z = 1, w = z;
        int q = 1; q++;
        int s = 1; s = 2;
        int t = 1; System.out.println(t++);
        int u = 1; u += 1;
        int v = 1; int vv = v += 1;
        final int f = 1;
        int ignored = 1;
        int unused = 1;
        int unusedThing = 1;
        int _u = 1;
        int[] arr = new int[1]; arr[0] = 1;
        for (int i = 0; ; ) { break; }
        for (int i = 0; ; i++) { break; }
        for (String e : new ArrayList<String>()) { }
        for (String e : new ArrayList<String>()) { e.length(); }
        for (String ignored2 : new ArrayList<String>()) { }
        try (InputStream in = null) { } catch (IOException e) { }
        try (InputStream in = null; InputStream in2 = in) { } catch (IOException e) { }
        Function<String, String> g = p -> "a";
        BiFunction<String, String, String> h = (p, o) -> o;
        BiFunction<String, String, String> h2 = (String p, String o) -> o;
        BiFunction<String, String, String> h3 = (_, o) -> o;
        Object o = null;
        if (o instanceof String str) { }
        if (o instanceof String str2 && str2.isEmpty()) { }
        switch (o) { case Integer i -> { } case String ss when ss.isEmpty() -> { } default -> { } }
        class Local { private int inner; private void never() { } }
        new Object() { private int anon; private void never() { } int k; };
        r.run(); g.apply(""); h.apply("", ""); h2.apply("", ""); h3.apply("", "");
    }

    private void neverCalled() { }
    private void recursive(int n) { recursive(n - 1); }
    private void called(int p1, int p2) { System.out.println(p1); }
    public void open(int p1) { }
    protected void prot(int p1) { }
    void pack(int p1) { }
    private static void stat(int p1) { stat2(1); }
    private static void stat2(int p2) { p2 = 1; }
    private void byReference(String s) { }
    private void overloaded(int i) { }
    private void overloaded(String i) { }
    private void overloaded(Object i) { }
    private <T> void generic(T t) { }
    private void varargs(int... is) { }
    @Deprecated private void annotatedMethod() { }
    @SuppressWarnings("unused") private void silencedMethod(int i) { }
    @SuppressWarnings({"all", "x"}) private void silencedMethod2(int i) { }
    private void readObject(ObjectInputStream in) { }
    private void writeObject(ObjectOutputStream out) { }
    private Object readResolve() { return null; }
    private Object writeReplace() { return null; }
    private void readObjectNoData() { }
    private void readObject() { }
    private void unusedArg(int unused, int ignored) { }
    private void ifNot(int i, int j) { if (i > 0) { } }
    private native void nat(int i);
    private void shadow(int i) { Runnable r = () -> { int k = i; }; }
    private void thrower(int i) { throw new UnsupportedOperationException(); }

    void n() {
        called(1, 2);
        Consumer<String> c = this::byReference;
        overloaded("a");
        generic(1);
        varargs();
        this.<String>generic("a");
        ifNot(1, 2);
        new Unused(1).shadow(1);
        thrower(1);
        nat(1);
        unusedArg(1, 2);
        Unused.stat(1);
        unknown(1);
        overloaded(unknownThing);
    }

    interface I { private void inInterface(int i) { } default void d(int i) { } }
    enum E { A { private int inConstant; }; private int inEnum; private void inEnumM() { } private E() { } }
    record R(int comp) { private static int inRecord; private void recordM() { } R(int comp) { this.comp = 1; } }
    record Q(int comp) { Q { } private Q(int comp, int two) { this(1); } }
    static class Nested { private int fromOuter; private int notUsed; private void fromOuterM() { } }
    int out(Nested n) { n.fromOuterM(); return n.fromOuter; }
    abstract static class Abs { abstract void ab(int i); private int x; { x = 1; } }
    @lombok.Data static class Dat { private int data; }
    @lombok.Value class Val { private int data; }
    static class ByName { private int data; private void m1() { } void n1() { ByName b = null; b.data = b.data + 1; Object o = (Runnable) this::m1; } }
}

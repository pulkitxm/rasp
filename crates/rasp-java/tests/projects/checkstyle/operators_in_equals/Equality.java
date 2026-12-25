class Equality {
    boolean a, b, c, d;
    public boolean equals(Object o) { return a && b && c && d; }
    class A1 { @Override public boolean equals(Object o) { return a && b && c && d; } }
    class A2 { @Override public boolean equals(final Object o) { return a && b && c && d; } }
    class A3 { @Override public final boolean equals(Object o) { return a && b && c && d; } }
    class A4 { public boolean equals(Eq o) { return a && b && c && d; } }
    class A5 { boolean equals(Object o) { return a && b && c && d; } }
    class A6 { public boolean equals(Object o, int i) { return a && b && c && d; } }
    class A7 { public boolean equals() { return a && b && c && d; } }
    class A8 { public boolean equals(java.lang.Object o) { return a && b && c && d; } }
    class A9 { public Boolean equals(Object o) { return a && b && c && d; } }
    class B1 { public boolean equals(Object o) { if (a) { return a && b && c && d; } return false; } }
    class B2 { public boolean equals(Object o) { boolean q = a && b && c && d; return q; } }
    class B3 { public boolean equals(Object o) { Runnable r = new Runnable() { boolean z() { return a && b && c && d; } }; return a && b && c && d; } }
    class B4 { public static boolean equals(Object o) { return a && b && c && d; } }
    class B5 { public boolean equal(Object o) { return a && b && c && d; } }
    class B6 { public boolean equals(Object... o) { return a && b && c && d; } }
    class B7 { public boolean equals(Object[] o) { return a && b && c && d; } }
    class B8 { public <T> boolean equals(Object o) { return a && b && c && d; } }
    class B9 { public boolean equals(@Deprecated Object o) { return a && b && c && d; } }
    class C1 { public boolean equals(Object o) { return a && b && c && d && new Object() { boolean z() { return a && b && c && d; } }.z(); } }
    class C2 { boolean z = a && b && c && d; public boolean equals(Object o) { return a && b && c && d; } boolean y() { return a && b && c && d; } }
    abstract class C3 { public abstract boolean equals(Object o); boolean y() { return a && b && c && d; } }
    class C4 { public boolean equals(Object o) { java.util.function.BooleanSupplier s = () -> a && b && c && d; return a && b && c && d; } }
    class C5 { protected boolean equals(Object o) { return a && b && c && d; } }
    class C6 { public int equals(Object o) { return a && b && c && d; } }
    class C7 { public boolean equals(Object o) throws RuntimeException { return a && b && c && d; } }
    record C8(int q) { public boolean equals(Object o) { return a && b && c && d; } C8 { boolean z = a && b && c && d; } }
}

package p;

import java.util.*;
import java.util.function.*;

abstract class Missing<T> extends AbstractList<T> implements Comparable<Missing<T>>, Runnable, Unknown {
    public void run() { }
    public int compareTo(Missing<T> o) { return 0; }
    public int compareTo(Object o) { return 0; }
    public T get(int i) { return null; }
    public T get(Integer i) { return null; }
    public int size() { return 0; }
    public String toString() { return ""; }
    public boolean equals(Missing o) { return false; }
    public boolean equals(Object o) { return false; }
    protected Object clone() { return null; }
    private void clear2() { }
    public static void st() { }
    @Override public int hashCode() { return 1; }
    abstract public boolean add(T t);
    public <E> E[] toArray(E[] e) { return null; }
    public boolean remove(Object o) { return false; }
    public boolean unknown() { return false; }
    Runnable r = new Runnable() { public void run() { } public void other() { } };
    Object u = new Unknown() { public void run() { } public String toString() { return null; } };
    enum E { A { void m() { } public String toString() { return ""; } }, B; void m() { } public String toString() { return ""; } }
    record R(int x, String y) implements Supplier<String> { public int x() { return x; } public String y() { return y; } public String get() { return y; } public int hashCode() { return 1; } }
    interface I extends Comparator<String> { int compare(String a, String b); boolean equals(Object o); int hashCode(); default Comparator<String> reversed() { return null; } String toString(); Object clone(); void finalize(); }
    interface J { void a(List<String> l); }
    class K implements J { public void a(List l) { } }
    class L { void pack() { } private void priv() { } static void st() { } protected void prot() { } }
    class M extends L { void pack() { } void priv() { } static void st() { } public void prot() { } }
    class N<X extends Number> { void f(X x) { } }
    class O extends N<Integer> { void f(Integer i) { } void f(Number i) { } }
    class P extends N { void f(Number i) { } }
    @interface An { int hashCode(); String value(); }
    class Q implements Iterator<String> { public boolean hasNext() { return false; } public String next() { return null; } public void remove() { } }
}

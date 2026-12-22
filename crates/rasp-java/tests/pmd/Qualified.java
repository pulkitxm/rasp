package p;

import static java.lang.Math.*;
import static java.util.Collections.emptyList;

import java.util.*;
import java.util.Map.Entry;
import java.util.concurrent.TimeUnit;

class Qualified extends AbstractList<String> implements Comparator<String> {
    static int late = Qualified.later + 1;
    static int later = Qualified.late, both = Qualified.later;
    static int again = Qualified.again;
    static Object lazy = (Runnable) () -> System.out.println(Qualified.afterwards);
    static Object deep = new Object() { int x = Qualified.afterwards; };
    static { int x = Qualified.afterwards; Qualified.late = 1; }
    int plain = Qualified.afterwards;
    { int x = Qualified.afterwards; }
    static int afterwards = 1;
    static int inst;
    java.util.List<java.util.List<java.lang.String>> list;
    java.util.Map.Entry<String, String> entry;
    java.util.Map.Entry<java.util.Map.Entry, ? extends java.util.Set<?>> entry2;
    Map.Entry<String, String> entry3;
    java.util.concurrent.TimeUnit unit = java.util.concurrent.TimeUnit.DAYS;
    java.util.concurrent.ConcurrentMap<String, String> conc;
    java.sql.Date date;
    p.Qualified self;
    p.Qualified.Inner inner;
    Qualified.Inner inner2;
    p.Qualified.Inner.Deeper deeper;
    p.Other other;
    p.Other.Nested nested;
    unknown.List unknown;
    unknown.List.Sub unknown2;
    java.util.List[] array = new java.util.List[1];
    java.util.List<String>[] array2;
    java.util.@Deprecated List<String> annotated;
    java.util.Map.@Deprecated Entry<String, String> annotated2;

    @java.lang.Override public String get(int i) { return java.lang.String.valueOf(i); }
    @Override public int size() { return java.lang.Math.max(1, Math.min(1, 2)); }
    @Override public int compare(String a, String b) { return Integer.compare(1, 2); }

    <List> void typeParameter(java.util.List<String> a) { }

    void statics(Object o) throws java.io.IOException, java.lang.Exception {
        double d = Math.PI + Math.abs(1) + java.lang.Math.E;
        Object l = Collections.emptyList();
        l = java.util.Collections.<String>emptyList();
        l = java.util.Collections.emptyList();
        l = Collections.emptySet();
        l = Qualified.of();
        l = p.Qualified.of();
        l = Qualified.<String>generic();
        l = Qualified.of(1);
        l = Qualified.this.size();
        l = Qualified.super.size();
        l = p.Qualified.this;
        l = java.util.List.class;
        l = java.util.List[].class;
        l = (java.util.List<String>) o;
        l = (java.util.function.Supplier<Object>) java.util.ArrayList::new;
        if (o instanceof java.util.List) { }
        if (o instanceof java.util.List<?> x && true) { }
        l = Qualified.inst + p.Qualified.inst;
        int inst = 1;
        l = Qualified.inst;
        l = Qualified.naturalOrder();
        l = Comparator.naturalOrder();
        l = Qualified.modCount2;
        l = Qualified.Inner.IN;
        l = p.Qualified.Inner.IN;
        l = Qualified.Inner.in();
        l = Entry.comparingByKey();
        l = Map.Entry.comparingByKey();
        l = java.util.Map.Entry.comparingByKey();
        l = java.util.Map.Entry.class;
        l = Color.RED;
        l = java.lang.Integer.MAX_VALUE;
        l = java.lang.System.out;
        java.lang.System.out.println();
        l = new java.util.ArrayList<>();
        l = new p.Qualified();
        l = new java.util.AbstractMap.SimpleEntry<>(1, 1);
        l = new java.util.HashMap<>() { java.util.Map.Entry e; };
        java.util.List List = null;
        java.util.Map a = null, Map = null;
        java.util.Set<java.util.Map.Entry> s = null;
        java.util.Set<java.util.List> s2 = null;
        l = java.util.List.of();
        for (java.util.Set Set : new ArrayList<java.util.Set>()) { }
        for (java.util.Set Set = null; ; ) { break; }
        try (java.util.Scanner Scanner = null; java.util.Scanner two = null) { }
        try (java.util.Scanner Formatter = null) { } catch (java.lang.RuntimeException | java.lang.Error e) { }
        java.util.function.Function<java.util.Set, java.util.Set> f = (java.util.Set Set) -> Set;
        class Date { }
        java.util.Date local;
        class Random { java.util.Random r; }
        java.util.Random random;
        switch (o) {
            case java.util.Set<?> Set -> { }
            case Color c when c == Color.BLUE -> { }
            case Color.RED -> { }
            default -> { }
        }
        java.util.Collection<String> Collection[] = null;
        java.util.Queue Queue, second;
    }

    void parameter(java.util.Set Set, java.util.Queue... q) { java.util.Set x; }

    static Object of() { return null; }
    static <T> T generic() { return null; }

    static class Inner {
        static int IN = Inner.IN2;
        static int IN2 = Qualified.Inner.IN + Qualified.late + Other.VALUE;
        static class Deeper extends java.util.ArrayList<java.lang.String> { }
        static Object in() { return Qualified.of() + "" + Qualified.Inner.in(); }
        static Object of() { return Qualified.of(); }
        Object member = Qualified.Inner.super.toString();
    }

    enum Color {
        RED(Color.CONST), BLUE(Color.valueOf("a")) { Object o = Color.CONST; }, GREEN(Color.RED);
        static final Object CONST = Color.RED;
        static final Object[] ALL = Color.values();
        Object field = Color.CONST;
        Color(Object o) { Object p = Color.CONST; }
    }

    interface Constants {
        int A = Constants.B;
        int B = Constants.A;
        @Tag(Constants.B) int C = 1;
        @Tag(value = Constants.B, type = java.util.List.class) void m();
    }

    @interface Tag { int value(); Class<?> type() default java.util.Map.class; }
}

@Qualified.Tag(Qualified.Constants.A)
class Other extends p.Qualified implements p.Qualified.Constants, java.io.Serializable {
    static final int VALUE = Other.A + Qualified.late + Constants.A + Qualified.Constants.B;
    static class Nested { }
    Object o = Qualified.of() + "" + Other.of() + p.Other.of() + Other.in() + Inner.in();
    Object p = p.Other.VALUE;
    Object q = Other.super.toString();
    java.awt.List awt;
    record Point(java.util.List<String> list, java.lang.String s) { static int Z = Point.Z; }
    java.lang.Object[] objects;
    List<java.lang.@Deprecated String> strings;
}

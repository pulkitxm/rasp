package p;

import java.util.*;
import java.util.function.*;
import java.util.stream.*;

class Lambdas<X> {
    private final String text = "a";
    Lambdas<X> next;
    Function<String, String> field = s -> s.trim();
    Supplier<Object> supplier = () -> text.trim();
    static final Function<String, Integer> PARSE = s -> Integer.parseInt(s);

    static <A> List<A> combine(List<A> a, List<A> b) { return a; }
    static <A, B> Map<A, B> flat(Map<A, List<B>> m) { return m.entrySet().stream().collect(Collectors.toMap(e -> e.getKey(), e -> only(e.getValue()))); }
    static <A> A only(Iterable<A> a) { return null; }
    static <A> Matcher<A> all(Matcher<? super A>... m) { return null; }
    static <A> Matcher<A> not(Matcher<A> m) { return null; }
    static <A> Supplier<A> memoize(Supplier<A> s) { return s; }
    static boolean isGood(Tree t, String s) { return true; }
    static boolean isTree(Object t, Object s) { return true; }
    interface Matcher<A> { boolean matches(A a, String s); }
    interface Tree { }
    interface SubTree extends Tree { }

    Supplier<Matcher<SubTree>> lazy = memoize(() -> all((t, s) -> isGood(t, s), not((t, s) -> isGood(t, s)), special()));
    Supplier<Matcher<Tree>> lazy2 = memoize(() -> all((t, s) -> isGood(t, s), not((t, s) -> isTree(t, s))));
    Matcher<SubTree> direct = all((t, s) -> isGood(t, s));
    static Matcher<Tree> special() { return null; }

    void a(List<String> list, Map<String, List<String>> map, Object o) {
        HashMap<String, List<String>> m1 = list.stream().collect(Collectors.toMap(String::trim, this::one, (l1, l2) -> combine(l1, l2), HashMap::new));
        HashMap<String, List<String>> m2 = list.stream().collect(Collectors.toMap(String::trim, x -> one(x), (l1, l2) -> Lambdas.combine(l1, l2), () -> new HashMap<>()));
        list.forEach(x -> print(x));
        list.forEach(x -> this.print(x));
        list.forEach(x -> { print(x); });
        list.forEach(x -> System.out.println(x));
        list.stream().map(x -> x.length()).forEach(i -> System.out.println(i));
        list.stream().map((x) -> { return x.length(); });
        list.stream().map((String x) -> x.length());
        list.stream().map((var x) -> x.length());
        list.stream().map((@Deprecated String x) -> x.length());
        list.stream().map((final String x) -> x.length());
        list.stream().map(x -> (x.length()));
        list.stream().map(x -> (x).length());
        list.stream().map(x -> x.concat(x));
        list.stream().map(x -> x.concat("a"));
        list.stream().map(x -> String.valueOf(x));
        list.stream().map(x -> Integer.toString(x.length()));
        list.stream().mapToInt(x -> Integer.valueOf(x));
        list.stream().mapToInt(x -> x.length()).map(i -> Math.abs(i)).mapToObj(i -> Integer.toString(i));
        list.stream().sorted((a, b) -> a.compareTo(b)).sorted((a, b) -> b.compareTo(a));
        list.stream().filter(x -> x.isEmpty()).filter(x -> !x.isEmpty()).anyMatch(x -> "a".equals(x));
        list.stream().filter(x -> text.equals(x)).filter(x -> this.text.equals(x)).filter(x -> next.text.equals(x));
        list.stream().filter(x -> get().equals(x)).filter(x -> new Object().equals(x)).filter(x -> ((Object) text).equals(x));
        list.stream().filter(x -> super.equals(x)).filter(x -> equals(x)).filter(x -> String.class.equals(x));
        list.stream().filter(x -> (text + "a").equals(x)).filter(x -> new String[1].equals(x)).filter(x -> new String[] {"a"}[0].equals(x));
        list.stream().filter(x -> (o == null ? text : "b").equals(x));
        list.stream().map(x -> unknown(x)).map(x -> Unknown.call(x));
        list.stream().map(x -> x.unknown());
        Object p = (Function<String, Integer>) x -> x.length();
        Object q = x -> x.length();
        var r = (Function<String, Integer>) x -> x.length();
        Runnable run = () -> run();
        Runnable run2 = () -> { run(); };
        Runnable run3 = () -> list.size();
        Supplier<Integer> s = () -> list.size();
        Comparator<String> c = (a, b) -> a.compareTo(b);
        Comparator<String> c2 = Comparator.comparing(x -> x.length());
        Comparator<String> c3 = Comparator.comparing((String x) -> x.length()).reversed();
        BiFunction<String, Object, Boolean> eq = (a, b) -> a.equals(b);
        BiFunction<String, Object, Boolean> eq2 = (a, b) -> b.equals(a);
        BiFunction<Integer, Integer, Integer> max = (a, b) -> Math.max(a, b);
        Function<Integer, String> amb = i -> i.toString();
        Function<Integer, String> amb2 = i -> Integer.toString(i);
        over(x -> x.length());
        over(x -> String.valueOf(x));
        over2(() -> run());
        over2(() -> list.size());
        over3(x -> ov(x));
        over3(x -> x.trim());
        exec(() -> thrower());
        map.forEach((k, v) -> two(k, v));
        map.forEach((k, v) -> two(v, k));
        map.computeIfAbsent("a", k -> create(k)).add("b");
        map.computeIfAbsent("a", k -> new ArrayList<>()).add("b");
        String str = "a" + list.stream().map(x -> x.trim()).findFirst();
        Object cond = o == null ? (Function<String, String>) x -> x.trim() : null;
        Function<String, String> cond2 = o == null ? x -> x.trim() : x -> x;
        Function<String, Function<String, String>> nest = x -> y -> x.concat(y);
        Function<String, Supplier<String>> nest2 = x -> () -> x.trim();
        list.stream().flatMap(x -> list.stream().map(y -> y.trim()).filter(y -> x.equals(y)));
        new Thread(() -> run());
        new Thread(() -> run()) { };
        var inferred = list.stream().map(x -> x.trim());
        var inferred2 = list.stream().map(x -> x.trim()).collect(Collectors.toList());
        new Holder<>(x -> x.toString());
        Holder<String> h = new Holder<>(x -> x.trim());
        Holder<String> h2 = new Holder<>(x -> x.trim()) { };
        int[] arr = null;
        IntFunction<int[]> cl = i -> arr.clone();
        Supplier<int[]> cl2 = () -> arr.clone();
        Function<int[], int[]> cl3 = i -> i.clone();
        Function<String, Class<?>> gc = i -> i.getClass();
        Supplier<Class<?>> gc2 = () -> getClass();
        Function<Object[], List<Object>> var = i -> Arrays.asList(i);
        Function<String, List<String>> var2 = i -> Arrays.asList(i);
        Function<String, String> fmt = i -> String.format(i);
        Function<String, List<String>> tas = i -> Collections.<String>singletonList(i);
        ToIntFunction<List<String>> size = l -> l.size();
        Function<Lambdas, Object> raw = l -> l.get();
        Function<Lambdas<X>, Object> gen = l -> l.get();
        UnaryOperator<X> id = v -> identity(v);
        Object yy = switch (1) { case 1 -> (Supplier<String>) () -> text.trim(); default -> { Supplier<String> z = () -> text.trim(); yield z; } };
        try { } catch (Exception e) { Supplier<String> z = () -> e.getMessage(); }
    }

    Function<String, String> returned() { return x -> x.trim(); }
    Supplier<Function<String, String>> returned2() { return () -> { return x -> x.trim(); }; }
    Function<String, String>[] arrayOf() { return new Function[] {x -> returned()}; }
    X identity(X v) { return v; }
    List<String> one(String s) { return null; }
    List<String> create(String s) { return null; }
    void print(String s) { }
    Object get() { return null; }
    void run() { }
    void thrower() throws Exception { }
    void exec(Runnable r) { }
    void two(String a, List<String> b) { }
    void two(List<String> b, String a) { }
    void over(Function<String, Integer> f) { }
    void over(ToIntFunction<String> f) { }
    void over2(Runnable r) { }
    void over2(Callable2 r) { }
    interface Callable2 { Object call() throws Exception; }
    void over3(Function<String, String> f) { }
    void over3(Consumer<String> f) { }
    String ov(String s) { return s; }
    void ov(Integer s) { }
    static class Holder<T> { Holder(Function<T, String> f) { } }

    class Inner {
        Runnable r = () -> run();
        Supplier<Object> s = () -> own();
        Supplier<Object> t = () -> Lambdas.this.get();
        Object own() { return null; }
        class Deep extends ArrayList<String> { Runnable r = () -> run(); Supplier<Object> s = () -> own(); IntSupplier t = () -> size(); }
    }

    enum E {
        A(x -> x.trim()), B(x -> x.trim()) { };
        E(Function<String, String> f) { }
        E() { this(x -> x.trim()); }
    }

    static class Up extends Holder<String> { Up() { super(x -> x.trim()); } Up(int i) { super((x) -> { return x.trim(); }); } }
}

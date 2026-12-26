package p;

import java.util.Collection;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Function;
import java.util.function.Supplier;
import java.util.stream.Collectors;
import java.util.stream.Stream;

class LambdasNested {
    interface Matcher<A> {
        boolean matches(A a, String s);
    }

    interface Tree {
    }

    interface SubTree extends Tree {
    }

    private final Supplier<Matcher<SubTree>> matcher =
            memoize(() -> all((t, s) -> isGood(t, s), not((t, s) -> isKnown(t, s)), special()));

    static <A, B> Map<A, B> flatten(Map<A, Collection<B>> map) {
        return copyOf(transform(map, values -> only(values)));
    }

    static <A, B> Map<A, B> copyOf(Map<? extends A, ? extends B> map) {
        return new HashMap<>(map);
    }

    static <A, B, C> Map<A, C> transform(Map<A, B> map, Function<? super B, C> function) {
        return new HashMap<>();
    }

    static <A> A only(Iterable<A> values) {
        return values.iterator().next();
    }

    HashMap<String, List<String>> gather(Stream<String> names) {
        return names.collect(
                Collectors.toMap(String::trim, this::listOf, (l1, l2) -> combine(l1, l2), HashMap::new));
    }

    void gatherLocal(Stream<String> names) {
        HashMap<String, List<String>> found = names.collect(
                Collectors.toMap(String::trim, this::listOf, (l1, l2) -> combine(l1, l2), HashMap::new));
        found.clear();
    }

    private List<String> listOf(String name) {
        return List.of(name);
    }

    private static <T> List<T> combine(List<T> first, List<T> second) {
        return first.isEmpty() ? second : first;
    }

    private static boolean isGood(Tree tree, String name) {
        return tree != null && name != null;
    }

    private static boolean isKnown(Tree tree, String name) {
        return tree == null || name == null;
    }

    private static Matcher<Tree> special() {
        return LambdasNested::isGood;
    }

    @SafeVarargs
    static <A> Matcher<A> all(Matcher<? super A>... matchers) {
        return (a, s) -> matchers.length == 0;
    }

    static <A> Matcher<A> not(Matcher<A> matcher) {
        return (a, s) -> !matcher.matches(a, s);
    }

    static <A> Supplier<A> memoize(Supplier<A> supplier) {
        return supplier;
    }
}

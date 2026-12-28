/* License */
package com.example;

import static java.util.Map.entry;
import java.util.*;
import java.util.function.Function;

/** Javadoc {@link List}. <p>More</p> @param <T> type */
@Deprecated(since = "1", forRemoval = false)
public sealed abstract class A<T extends Comparable<T> & Runnable> extends B implements C, D permits E {
  private static final int[] XS = {1, 2, 0x1F, 1_000, 'a', '\n'}; // tail
  enum Color { RED("r") { @Override int v() { return 1; } }, GREEN; Color(String... s) {} int v() { return 0; } }
  record Point(int x, @NonNull int y) { Point { if (x < 0) throw new IllegalArgumentException("x" + x); } }
  @interface Note { String value() default "x"; int[] n() default {}; }
  static { System.out.println("init"); }
  <R> R map(Function<? super T, ? extends R> f, final int... rest) throws IOException, Error {
    // comment
    for (int i = 0, j = 1; i < 10; i++, j--) { if (i == 3) continue; else if (j > 2) break; else { } }
    for (var e : list) do { x += 1; } while (x < 5);
    outer: while (true) { switch (x) { case 1: case 2: y(); break outer; default: } }
    int r = switch (o) { case String s when s.length() > 1 -> 1; case Point(int a, var b) -> { yield a; } default -> -1; };
    try (var in = open(); var out = in) { } catch (A | B e) { } finally { }
    Runnable q = () -> {}; Function<String, Integer> g = String::length; int[][] m = new int[3][];
    String t = """
        hello "world"
          more\
        """;
    synchronized (this) { assert x > 0 : "msg"; }
    return a ? b : (T) c instanceof D d && ~e >>> 2 != f ? new A<>() { int z; } : null;
  }
}

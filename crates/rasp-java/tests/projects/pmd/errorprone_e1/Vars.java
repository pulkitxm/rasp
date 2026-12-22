package p;
import java.util.*;
class Vars { void o(Object... a) {} void s(String... a) {} void i(int... a) {} void l(List<String>... a) {} void ss(String[]... a) {} static <T> void g(T... t) {} void m(String f, Object... a) {} Vars(Object... a) {} Vars(int x, String... a) { this(x, (String[]) null); }
  enum En { A(null), B((Object[]) null), C(new String[0]); En(Object... a) {} }
  void t(String[] sa, Object[] oa, Object ob, int[] ia, Integer[] ig, List<String>[] la, Unknown u, Unknown[] ua) {
    o(null); o(sa); o(oa); o(ob); o(ia); o(ig); o((Object) null); o((Object[]) null); o(new String[] { "a" }); o(new String[2]); o(1, null); s(null); s(sa); s("a"); i(null); i(ia); l(null); l(la); ss(null); ss(sa); ss(new String[][] {}); g(null); g(sa); g(ia); m("a", null); m("a", sa); m(null); m("a"); o(u); o(ua); s(u); s(ua); new Vars(sa); new Vars(1, null); new Vars((sa)); String.format("a", sa); Arrays.asList(sa); Arrays.asList(ig); List.of(sa); EnumSet.of(Thread.State.NEW, null); o(new int[][] {}); o(ob == null ? sa : null); o(List.of()); this.<String>g(null); o((sa)); new Vars(sa) { }; String.format("a", (Object[]) sa); String.format("%s", new Integer[] { 1 }); Vars.<Object>g(sa); } }

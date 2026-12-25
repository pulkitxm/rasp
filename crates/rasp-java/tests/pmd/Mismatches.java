package t;

import java.util.*;
import java.util.concurrent.*;

class Mismatches<T, N extends Number> extends ArrayList<T> {
  enum Color { RED }
  interface Face { }
  static final class Closed { }

  void collections(List<String> s, Collection<Integer> c, Set<? extends Number> w, List<? super Integer> l,
      List<?> u, List raw, Deque<Long> d, Object o, int i, long j, Integer k, List<T> t, List<N> n,
      T one, N num, missing.Thing thing, List<missing.Thing> things, Face face, List<Face> faces,
      List<Closed> closed, StringBuilder b) {
    s.contains(i);
    s.contains(k);
    s.contains("x");
    s.contains(o);
    s.contains(b);
    s.contains(null);
    s.contains('c');
    s.contains(1.5);
    s.remove(i);
    s.remove(k);
    s.remove((Object) i);
    s.indexOf(k);
    s.lastIndexOf(k);
    s.indexOf(face);
    c.contains("x");
    c.contains(j);
    c.contains(i);
    c.contains((short) 1);
    c.contains('c');
    c.contains(face);
    c.remove(j);
    c.remove("x");
    c.remove(i);
    w.contains("x");
    w.contains(i);
    w.contains(j);
    l.contains("x");
    u.contains("x");
    raw.contains("x");
    d.removeFirstOccurrence(i);
    d.removeLastOccurrence("x");
    d.removeLastOccurrence(j);
    t.contains("x");
    t.contains(one);
    n.contains("x");
    n.contains(i);
    n.contains(num);
    s.contains(one);
    s.contains(num);
    c.contains(num);
    s.contains(thing);
    things.contains("x");
    faces.contains("x");
    faces.contains(b);
    faces.contains(closed);
    closed.contains(face);
    closed.contains("x");
    contains("x");
    this.contains("x");
    this.contains(i);
    s.contains(new int[0]);
    s.contains(new String[0]);
    s.contains(List.of("x"));
    s.contains(new HashMap<String, List<? extends Number>>());
    s.contains(new Object() { });
    s.contains(Color.RED);
    s.contains(String.class);
    s.contains(() -> { });
    s.contains(i == 1 ? "a" : 3);
    List<List<String>> nested = null;
    nested.contains(k);
    nested.contains(new ArrayList<Integer>());
    nested.contains(new HashSet<String>());
    List<int[]> ints = null;
    ints.contains(new long[0]);
    ints.contains(new int[0]);
    ints.contains(i);
    List<Map.Entry<String, Integer>> entries = null;
    entries.contains("x");
    new ArrayList<String>().contains(k);
    new ArrayList<String>() { }.contains(k);
    (s).contains(k);
    Arrays.asList(1, 2).contains("x");
    Arrays.asList(1, 2).contains(3L);
    new Vector<Integer>().contains("x");
    getList().contains("x");
    s.subList(0, 1).contains(k);
    List<@Deprecated String> marked = null;
    marked.contains("x");
  }

  List<Integer> getList() { return null; }

  void bulk(List<String> s, List<Integer> i, Collection<? extends Number> w, List raw, Set<Object> o,
      List<Long> l, Collection<?> u, missing.Bag bag) {
    s.removeAll(i);
    s.retainAll(i);
    s.containsAll(i);
    s.containsAll(s);
    s.containsAll(o);
    s.containsAll(w);
    s.containsAll(raw);
    s.containsAll(u);
    raw.containsAll(i);
    w.containsAll(s);
    w.containsAll(l);
    i.removeAll(l);
    i.removeAll(bag);
    i.removeAll(null);
    i.removeAll(List.of("a"));
    i.removeAll(Collections.singleton("a"));
    i.removeAll(new HashSet<>(s));
    s.addAll(i);
  }

  void maps(Map<String, Integer> m, Map<Integer, String> n, Map raw, HashMap<Color, Long> h, Map<?, ?> u,
      Hashtable<String, Integer> t, ConcurrentHashMap<String, Integer> c, EnumMap<Color, String> e,
      Map<? extends Number, ? super Integer> w, int i, long l, Object o, Properties p,
      Map<Class<?>, List<String>> k, Map<T, N> v) {
    m.containsKey(i);
    m.containsKey("x");
    m.get(i);
    m.get("x");
    m.get(o);
    m.getOrDefault(i, 1);
    m.getOrDefault("x", 1);
    m.remove(i);
    m.remove("x");
    n.get("x");
    n.get(i);
    n.get(l);
    n.get((byte) 1);
    n.get('c');
    raw.get(i);
    u.get(i);
    h.get("x");
    h.get(Color.RED);
    h.containsValue(1);
    h.containsValue(1L);
    h.containsValue("x");
    m.containsValue("x");
    m.containsValue(i);
    t.contains("x");
    t.contains(1);
    t.containsValue("x");
    t.containsKey(1);
    c.contains("x");
    c.contains(1);
    e.get("x");
    e.remove("x");
    w.get("x");
    w.get(1);
    w.containsValue("x");
    m.remove(1, 1);
    m.remove("x", "x");
    m.remove("x", 1);
    m.remove(1, "x");
    p.get(1);
    p.containsKey(1);
    k.get("x");
    k.get(String.class);
    k.containsValue("x");
    v.get("x");
    v.containsValue("x");
    new TreeMap<String, String>().get(1);
    m.keySet().contains(1);
    m.values().contains("x");
    m.entrySet().contains("x");
    m.keySet().remove(1);
    m.keySet().removeAll(n.keySet());
    m.unknown(1);
    System.getenv().get(1);
  }
  class Inner<K> { List<Inner<K>> all; void x() { all.contains("x"); } }
  class Declared<K extends Comparable<K>, V> extends HashMap<K, V> {
    void x(List<String> s) { s.contains(this); s.contains(Mismatches.this); }
  }
}

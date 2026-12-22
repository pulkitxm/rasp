package p;

import java.util.*;

class Loops {
    private List<String> field;
    private String[] names;
    private int[] other;
    private Collection<String> coll;

    void good(List<String> list, String[] array, Iterable<String> it) {
        for (int i = 0; i < list.size(); i++) { System.out.println(list.get(i)); }
        for (int i = 0; i < array.length; i++) { System.out.println(array[i]); }
        for (int i = 0; i <= array.length - 1; i++) { System.out.println(array[i]); }
        for (int i = 0; i <= list.size() - 1; i += 1) { System.out.println(list.get(i)); }
        for (int i = 0; array.length > i; ++i) { System.out.println(array[i]); }
        for (int i = 0; i < this.names.length; i++) { System.out.println(this.names[i]); }
        for (int i = 0; i < names.length; i++) { System.out.println(this.names[i]); }
        for (int i = 0; i < field.size(); i++) System.out.println(field.get(i));
        for (int i = 0; i < this.field.size(); i++) System.out.println(field.get(i));
        for (Iterator<String> i = list.iterator(); i.hasNext(); ) { System.out.println(i.next()); }
        for (Iterator<String> i = it.iterator(); i.hasNext(); ) { String s = i.next(); }
        Iterator<String> j = list.iterator();
        for (; j.hasNext(); ) { String s = j.next(); }
        for (int i = 0, n = list.size(); i < n; i++) { System.out.println(list.get(i)); }
        for (int i = (0); (i < (list).size()); i++) { System.out.println((list).get((i))); }
        for (int i = 0; i < array.length; i = i + 1) { System.out.println(array[i]); }
        for (int i = 0x0; i < array.length; i++) { System.out.println(array[i]); }
        for (int i = 0; i < array.length; i++) { }
        for (int i = 0; i < array.length; i++) ;
        for (var i = 0; i < array.length; i++) { System.out.println(array[i]); }
        for (var i = list.iterator(); i.hasNext(); ) { i.next(); }
    }

    void bad(List<String> list, String[] array, Map<String, String> map) {
        for (int i = 0; i < list.size(); i++) { System.out.println(i); }
        for (int i = 0; i < array.length; i++) { array[i] = "a"; }
        for (int i = 0; i < array.length; i++) { array[i] += "a"; }
        for (int i = 0; i < other.length; i++) { other[i]++; }
        for (int i = 0; i < array.length; i++) { System.out.println(names[i]); }
        for (int i = 1; i < array.length; i++) { System.out.println(array[i]); }
        for (int i = 0; i < array.length; i += 2) { System.out.println(array[i]); }
        for (int i = 0; i < array.length - 1; i++) { System.out.println(array[i]); }
        for (int i = 0; i <= array.length; i++) { System.out.println(array[i]); }
        for (int i = 0; i < list.size(); i++) { list.set(i, "a"); }
        for (int i = 0; i < list.size(); i++) { list.remove(i); }
        for (long i = 0; i < array.length; i++) { System.out.println(array[(int) i]); }
        for (int i = 0; i != array.length; i++) { System.out.println(array[i]); }
        for (int i = array.length; i > 0; i--) { System.out.println(array[i]); }
        for (int i = 0; i < array.length; i++) { System.out.println(array[i + 1]); }
        for (Iterator<String> i = list.iterator(); i.hasNext(); ) { i.next(); i.next(); }
        for (Iterator<String> i = list.iterator(); i.hasNext(); ) { i.next(); i.remove(); }
        for (Iterator<String> i = list.iterator(); i.hasNext(); i.next()) { }
        for (Iterator<String> i = list.listIterator(); i.hasNext(); ) { i.next(); }
        for (ListIterator<String> i = list.listIterator(); i.hasNext(); ) { i.next(); }
        for (Iterator<String> i = map.keySet().iterator(); i.hasNext(); ) { i.next(); }
        for (int i = 0; i < map.size(); i++) { map.get(i); }
        for (int i = 0; i < list.subList(1, 2).size(); i++) { list.subList(1, 2).get(i); }
        for (; ; ) { }
        for (int i = 0; ; i++) { }
        for (int i = 0; i < list.size(); ) { list.get(i); i++; }
        for (int i = 0; i < coll.size(); i++) { ((List<String>) coll).get(i); }
        for (int i = 0; i < array.length; i++) { array[i].length(); array = null; }
        int k;
        for (k = 0; k < array.length; k++) { array[k].length(); }
        for (int i = 0; i < array.length && i < 5; i++) { array[i].length(); }
        int[][] deep = null;
        for (int i = 0; i < deep.length; i++) { deep[i][0] = 1; }
        for (int i = 0; i < deep[0].length; i++) { deep[0][i] = 1; }
        for (int i = 0; i < deep.length; i++) { for (int m = 0; m < deep[i].length; m++) { System.out.println(deep[i][m]); } }
        ArrayList<String> al = null;
        for (int i = 0; i < al.size(); i++) { al.get(i); }
        class Own extends ArrayList<String> { }
        Own own = null;
        for (int i = 0; i < own.size(); i++) { own.get(i); }
    }

    static class Range extends ArrayList<String> {
        void a() {
            for (int i = 0; i < size(); i++) { get(i); }
            for (int i = 0; i < this.size(); i++) { this.get(i); }
            for (int i = 0; i < super.size(); i++) { super.get(i); }
        }
    }
}

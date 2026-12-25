package p;

import static java.util.Map.entry;

import java.util.*;
import java.util.function.*;

class Leaks {
    static final <E> Iterable<E> entry(Iterable<E> i1, Iterable<E> i2) {
        return () -> entry(i1.iterator(), i2.iterator());
    }

    static final <E> Iterator<E> entry(Iterator<E> i1, Iterator<E> i2) {
        return null;
    }

    void local() {
        class Cache extends HashMap<String, String> {
        }
        Cache cache = new Cache();
        cache.clear();
    }
}

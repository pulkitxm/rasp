package shadow;

import java.util.Collections;
import java.util.List;
import java.util.Map;

public class Shadow extends Base {
    static class Base {
        private Base() { }
    }

    static class Other {
        private Other() { }
    }

    static class Generic<T> {
        private Generic() { }

        static class Child extends Generic<String> { }
    }

    static class Local {
        private Local() { }

        Object make() {
            return new Other() { };
        }
    }

    static class Missing extends Unknown.Local { }

    Map<String, List<String>> closed(Missing.Table<String, List<String>> table) {
        return Collections.unmodifiableMap(Missing.transform(table.rows(), Collections::unmodifiableList));
    }

    static <K, V> Map.Entry<K, V> entry(K key, V value) {
        return null;
    }

    static <K, V> Map<K, V> of(K first, V one, K second, V two) {
        return Missing.from(entry(first, one), entry(second, two), entry(second, one));
    }
}

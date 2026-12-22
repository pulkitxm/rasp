package difference;

import com.google.common.collect.Sets;
import com.google.common.collect.Sets.SetView;
import java.util.List;
import java.util.Map;

public class Difference {
    Object make() {
        return (new Parts<>(Sets.difference(left, right), Sets.difference(right, left), Sets.intersection(left, right)));
    }

    static <K, T> Changes<K, T> changes() {
        return (new Changes<>(List.of(), List.of(), List.of(Map.entry(key, entry))));
    }

    static class Parts<T> {
        private Parts(SetView<T> first, SetView<T> second, SetView<T> shared) { }
    }

    static class Changes<K, T> {
        Changes(List<K> removed, List<Map.Entry<K, List<T>>> changed, List<Map.Entry<K, T>> added) { }
    }
}

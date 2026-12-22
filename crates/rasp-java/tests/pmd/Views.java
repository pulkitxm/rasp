package views;

import com.google.common.collect.ImmutableMap;
import com.google.common.collect.ImmutableSet;
import com.google.common.collect.Maps;
import java.util.Collections;
import java.util.Map;
import java.util.SortedMap;
import java.util.function.BiConsumer;

abstract class Views<R, C, V> {
    abstract SortedMap<R, Map<C, V>> rows();

    SortedMap<R, Map<C, V>> locked() {
        return (Collections.unmodifiableSortedMap(Maps.transformValues(rows(), Collections::unmodifiableMap)));
    }

    SortedMap<R, Map<C, V>> unresolved(Missing<R, C, V> missing) {
        return (Collections.unmodifiableSortedMap(Maps.transformValues(missing.rows(), Collections::unmodifiableMap)));
    }

    ImmutableMap<R, ImmutableSet<V>> copied(Missing<R, C, V> missing) {
        return ImmutableMap.copyOf(Maps.transformValues(missing.build().asMap(), ImmutableSet::copyOf));
    }

    void each(Missing<R, C, V> missing, BiConsumer<R, ImmutableSet<V>> consumer) {
        copied(missing).forEach((row, values) -> consumer.accept((row), values));
    }
}

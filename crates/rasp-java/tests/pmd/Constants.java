package constants;

import java.util.List;

public class Constants {
    static final int[] SIZES = {};
    static final int[] FILLED = {1, 2};
    static final Object SHARED = new Object();
    static int counter;
    final int number = 1;
    final String text = "a" + 1;
    final Class<?> type = String.class;
    final Object nothing = null;
    final int sum = number + 1;
    final int negated = -1;
    final Object shared = SHARED;
    final Object qualified = Constants.SHARED;
    final int length = SIZES.length;
    final int filled = FILLED.length;
    final int field = counter;
    final int added = counter + 1;
    final int maximum = Integer.MAX_VALUE;
    final int[] empty = new int[0];
    final int[] also = {};
    final int[] single = {1};
    final int[] typed = new int[] {};
    final int[] sized = new int[1];
    final int[][] nested = new int[0][];
    final int first = 1, second = first, third;
    final List<String> names = List.of();
    final boolean tested = SHARED instanceof String;
    final Thread.State state = Thread.State.NEW;
    final Object lock = new Object[0];
    final Object used = new Object[0];
    final int chosen = true ? 1 : 2;
    final long cast = (long) 1;
    final int parenthesized = (1);
    final int inherited = Holder.HELD;
    int open = 1;
    static final int CLOSED = 1;
    @lombok.Builder.Default
    final int built = 1;

    {
        third = 1;
    }

    void lock() {
        synchronized (lock) {
            open++;
        }
        synchronized (this) {
            open--;
        }
    }

    static void lock(Constants other) {
        synchronized (other.used) {
            counter++;
        }
    }

    interface Holder {
        int HELD = 1;
        String text = "a";
    }

    record Point(int x) {
        static final int ZERO = 0;
    }

    @lombok.experimental.UtilityClass
    static class Tools {
        final int one = 1;
    }

    Object anonymous = new Object() {
        final int inside = 2;
    };
}

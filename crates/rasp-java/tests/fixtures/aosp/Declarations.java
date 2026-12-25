package demo.sample;

import demo.docs.OnlyInDocs;

import java.util.*;
import java.util.function.Function;

/**
 * A class that shows declarations, see {@link OnlyInDocs#value}.
 *
 * @param <T> the element type
 * @author nobody
 */
@Deprecated
@SuppressWarnings({"unchecked", "rawtypes"})
public final class Declarations<T extends Comparable<T> & java.io.Serializable, U>
        extends AbstractList<T> implements Iterable<T>, AutoCloseable {
    private static final int[] TABLE = {
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
        26, 27, 28, 29, 30
    };
    private static final int[][] MATRIX = {
        {1, 0, 0},
        {0, 1, 0},
        {0, 0, 1},
    };
    int a, b = 2, c[] = new int[3], d[][];

    @Override
    public T get(int index) {
        return null;
    }

    @Override
    public int size() {
        return 0;
    }

    private Map<String, List<Map<Integer, Function<? super T, ? extends U>>>> aVeryLongFieldName =
            new HashMap<String, List<Map<Integer, Function<? super T, ? extends U>>>>();

    public <R extends T, S> Declarations(final R first, @SafeVarargs S... rest)
            throws java.io.IOException, IllegalStateException {
        super();
    }

    static {
        System.out.println("static");
    }

    {
        b = 3;
    }

    protected static synchronized native void order();

    abstract static class Inner<X> {
        abstract X make(
                Map<String, Integer> parameterNumberOne,
                Map<String, Integer> parameterNumberTwo,
                int three);
    }

    int legacy()[] {
        return new int[] {
            1, 2,
        };
    }

    void receiver(@Tag Declarations<T, U> this, int x) {}

    @interface Tag {
        int value() default 1;

        String[] names() default {};

        Class<?> type() default Object.class;
    }

    @Tag(
            value = 1,
            names = {"one", "two"},
            type = Declarations.class)
    @Override
    public @Tag String toString() {
        return "";
    }

    private enum Color implements Runnable {
        RED,
        GREEN {
            @Override
            public void run() {}
        },
        @Deprecated
        BLUE(1, 2) {},
        ;

        Color(int... values) {}

        public void run() {}
    }

    enum Empty {}

    enum Plain {
        A,
        B,
        C
    }

    enum WithComments {
        ONE, // the first
        /** Two. */
        TWO,
        THREE // the last
    }

    record Point(int x, int y) {
        Point {
            if (x < 0) throw new IllegalArgumentException();
        }

        static Point origin() {
            return new Point(0, 0);
        }
    }

    record Long(
            @Tag String theFirstComponentOfTheRecord,
            Map<String, List<Integer>> theSecondComponentOfTheRecord)
            implements Comparable<Long> {
        public int compareTo(Long other) {
            return 0;
        }
    }

    sealed interface Shape permits Circle, Square {}

    public static non-sealed class Circle implements Shape {}

    static final strictfp class Square implements Shape {}

    public void close() {}
}

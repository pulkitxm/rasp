package example;

import java.util.List;
import java.util.Map;

public interface Modifiers {
    public static final int A = 1, B = 2;
    static int C = 3;
    int D = 4;

    public abstract void one();

    abstract void two();

    public void three();

    public default void four() {
        interface LocalInterface {
        }
        enum LocalEnum {
        }
        record LocalRecord() {
        }
    }

    public static void five() {
    }

    private void six() {
    }

    public static class Nested {
        final static void seven() {
        }

        private final void eight() {
        }

        public final void nine() {
        }
    }

    public static enum Kind {
        X;
        public void ten() {
        }
    }

    public enum OtherKind {
    }

    public static interface Deep {
        public static final String S = "";
    }

    public static @interface Mark {
        public static final int E = 1;

        public abstract int value();

        public static class Inside {
        }

        public static enum InsideEnum {
        }

        public static interface InsideInterface {
        }
    }

    public static final record Point(int x) {
        public final int y() {
            return x;
        }
    }
}

final class Last {
    final void one() {
    }

    @SafeVarargs
    final <T> void two(T... all) {
    }

    @java.lang.SafeVarargs
    private final <T> void three(T... all) {
    }

    private final void four() {
        Object o = new Object() {
            final void five() {
            }

            private final void six() {
            }
        };
    }
}

enum Plain {
    A;

    private Plain() {
    }

    private Plain(int a, List<String> b, Map<String, ? extends List<?>>[] c, int e[], int[]... d) {
    }

    final void one() {
    }
}

enum WithBody {
    A {
        final void one() {
        }
    };

    final void two() {
    }
}

abstract interface Wrong {
}

class Outer {
    static interface One {
    }

    static enum Two {
    }

    static @interface Three {
    }

    abstract @interface Four {
    }

    abstract interface Five {
    }

    static final record Six() {
    }

    public static class Seven {
    }

    void resources(java.io.Closeable c) throws Exception {
        try (final java.io.Closeable a = c; @Deprecated final var b = c; java.io.Closeable d = c) {
            a.close();
        }
        try (c) {
            c.close();
        }
    }
}

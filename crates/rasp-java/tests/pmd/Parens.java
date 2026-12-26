package parens;

import java.util.function.Function;
import java.util.function.Supplier;

abstract class Parens {
    int a;
    int b;
    boolean t;
    String s;
    int[] array = {(1 + 2), (3), (a = 4), (-5)};
    Object field = (new Object());

    int returned() {
        return (a + b);
    }

    void assign(long l, Object o) {
        a = (b = 2);
        a = (b * 2);
        a = (t ? 1 : 2);
        a += (b);
        a = ((b));
        a = (((a + b)));
        a = (a * b) + 1;
        a = a * (b + 1);
        a = a * (b * 2);
        a = a / (b * 2);
        a = a * (b / 2);
        a = (a * b) / 2;
        a = 1 + (2 + 3);
        a = 1 - (2 + 3);
        a = (1 + 2) + 3;
        a = (1 - 2) - 3;
        s = "x" + (1 + 2);
        s = "x" + ("y" + 2);
        s = (1 + 2) + "x";
        s = ("a" + 2) + "x";
        t = (a == 1) == (b == 2);
        t = (a == 1) == t;
        t = t && (t && t);
        t = t || (t && t);
        t = (t || t) || t;
        a = a & (b & 1);
        a = (a << 1) << 2;
        a = a << (b << 2);
        t = !(t);
        t = !(t && t);
        a = -(a);
        a = -(-a);
        a = (int) (l);
        a = (int) (l + 1);
        a = (int) (double) (l);
        t = (a < 1) ? t : !t;
        a = (t) ? (a) : (b);
        a = t ? (t ? 1 : 2) : 3;
        a = t ? 1 : (t ? 2 : 3);
        a = (t ? t : !t) ? 1 : 2;
        t = t ? (t = true) : t;
        a = array[(1)];
        a = array[(a + 1)];
        a = (array)[1];
        s = ("a" + "b").trim();
        s = (s).trim();
        s = ((String) o).trim();
        s = (String) (o);
        assign((1), (a + b));
        assign((a = 1), ((o)));
        t = (o instanceof String);
        t = (o instanceof String) && t;
        t = !(o instanceof String);
        t = (o) instanceof String;
        Object n = (Object) (new int[] {1, 2});
        Object m = new Object[(1 + 2)];
        (a)++;
        (this).a = 1;
        a = (a++) + 1;
    }

    void lambdas(int k) {
        Supplier<Integer> one = () -> (a + b);
        Supplier<Integer> two = () -> (t ? 1 : 2);
        Supplier<Supplier<Integer>> three = () -> (() -> 1);
        Supplier<Integer> four = (() -> 1);
        Supplier<Integer> five = t ? (() -> 1) : (() -> 2);
        Function<Integer, Integer> six = t ? (x -> (x > 1 ? 1 : 2)) : null;
        Object seven = ((Supplier<Integer>) (() -> 1)).get();
        int eight = (switch (k) {
            default -> 1;
        });
        int nine = (switch ((k)) {
            case (1) -> (2 + 3);
            default -> 1;
        }) + 1;
        String ten = (switch (k) {
            default -> "a";
        }).trim();
    }

    void prints(Object o) {
        use((java.util.Collections.emptyList()));
        use((java.util.Collections.<String>emptyList()));
        use((new java.util.ArrayList<java.util.Map.Entry<String, Integer>>(12)));
        use((new int[3][2][]));
        use((new int[][] {{1}}));
        use((new String[] {}));
        use((new String[0]));
        use((this.a + super.hashCode()));
        use((Parens.this.array[0] - 1));
        use((String.class));
        use((int[].class));
        use((String::valueOf));
        use((java.util.ArrayList::new));
        use((x -> x));
        use(((x, y) -> x));
        use((() -> {
        }));
        use((a = b));
        use((a += b));
        use((t ? "one" : ("two" + 1)));
        use((o instanceof String));
        use((o instanceof String q && q.isEmpty()));
        use((compute(first(), second(), third(), fourth())));
        use((compute("0123456789012345678", second(), third())));
        use((compute(first(second(third(fourth(1, 2), 2), 3), 4), 5)));
        use((-a + ~b + (a + b) * 2));
        use(((int) (a + b) * 2));
        use((!(t && t) || t));
        use(("a string literal that is quite a bit longer than the limit"));
        use(("\u00e9\uD83D\uDE00 wide \t 😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀"));
        use((/* comment */ a /* other */ + b));
        use(
            (a
                + b));
    }

    abstract Object compute(Object... all);

    abstract void use(Object o);

    abstract Object first(Object... all);

    abstract Object second(Object... all);

    abstract Object third(Object... all);

    abstract Object fourth(Object... all);

    @SuppressWarnings(("a" + "b"))
    void annotated() {
        if ((t)) {
            while ((t && t)) {
                synchronized ((this)) {
                    throw (new RuntimeException());
                }
            }
        }
        for (int i = (0); (i < 1); i = (i + 1)) {
            assert (i > 0) : ("no");
        }
        for (Object o : (new Object[0])) {
            do {
                use((o));
            } while ((t));
        }
    }
}

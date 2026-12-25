package example;

import java.util.ArrayList;
import java.util.List;

class Mistakes {
    static Mistakes getInstance() {
        return null;
    }

    static Mistakes getInstance(int a) {
        return null;
    }

    static class Nested {
        static Nested getInstance() {
            return null;
        }
    }

    Object clone() {
        return null;
    }

    protected void finalize() {
    }

    int hashcode() {
        return 1;
    }

    long HashCode() {
        return 1;
    }

    int HASHCODE() {
        return 1;
    }

    void assignments(int a, int b, int[] c, boolean flag, List<Integer> list) {
        a = b = 2;
        a = (b = 2);
        if ((a = b) == 1) {
            a++;
        }
        if (flag = true) {
            a++;
        }
        while ((a = b) == 1) {
            b--;
        }
        while (list.add(a = 1)) {
            b--;
        }
        do {
            b--;
        } while ((a = b) == 1);
        for (a = 0, b = 1; (a = 3) < b; a++, b--) {
            c[a++] = 1;
        }
        c[a] = b++;
        list.add(a++);
        list.add(c[0] = 1);
        list.add(this.field = 1);
        list.add(--this.field);
        list.add((b) += 1);
        Runnable r = () -> this.field = 1;
        Runnable s = () -> (this.field) = (1);
        int d = a = 1;
        switch (a = 1) {
            case 1 -> b = 1;
            default -> b++;
        }
        int e = switch (a) {
            case 1 -> b = 1;
            default -> b++;
        };
        assert (a = 1) == 1;
        while (switch (a) { case 1 -> flag = false; default -> true; }) {
            a++;
        }
        while (list.stream().anyMatch(x -> x == this.field++)) {
            a++;
        }
        synchronized (this.other = "") {
            a++;
        }
        return;
    }

    int field;
    Object other;

    void loops(boolean b) {
        while (b) {
            break;
        }
        while (b) {
            {
                continue;
            }
        }
        for (;;) {
            try {
                b = true;
            } finally {
                break;
            }
        }
        for (;;) break;
        do {
            switch (1) {
                case 1:
                    break;
            }
            return;
        } while (b);
        for (String s : new String[0]) {
            switch (s) {
                default: {
                    break;
                }
            }
            if (b) {
                break;
            }
        }
        for (int i = 0; i < 3; i++) {
            for (int j = 0; j < 3; i++) {
                b = !b;
            }
            for (int j = 0; j < 3; j += i) {
                b = !b;
            }
            for (int j = 0; j < 3; j++, i = 4) {
                b = !b;
            }
            for (; i < 3; i++) {
                b = !b;
            }
        }
    }

    void unary(int a, boolean b) {
        b = !!b;
        b = !(!b);
        a = - -a;
        a = ~-~a;
        a = -a++;
        a = -1;
        b = !(a == 1);
        b = !(a < 1) && !(a >= 2);
        b = !(b && b);
        b = !((a != 1));
        b = !(other instanceof String);
        b = !b == b;
    }

    int octal() {
        long a = 012L;
        int b = 07, c = 010, d = 0, e = 00, f = 0_7, g = 0_17, h = 0x10, i = 0b11;
        double j = 010.5, k = 09e1;
        String s = "\18\1\07" + "\012" + "\0123" + "\3771" + "\458" + "\456" + "\\18" + "\u0031" + "\79";
        return b;
    }

    void addresses() {
        String a = "127.0.0.1", b = "256.1.1.1", c = "::1", d = "1:2:3:4:5:6:7:8", e = "::ffff:1.2.3.4";
        String f = "1:2:3:4:5:6:7", g = "fe80::1::2", h = "a::", i = "::", j = "1.2.3", k = "1:2:3:4:5:6:1.2.3.4";
        String l = "0.0.0.0", m = "12345::", n = " 127.0.0.1", o = "1\u002e2.3.4", p = "1:2::3:4", q = ":::", r = ":1:2";
        String s = """
            10.0.0.1""";
    }

    void equality(Object o) {
        o.equals(null);
        equals((null));
        o.equals("");
        new Object().getClass();
        (new Object()).getClass().getName();
        o.getClass();
        o.notify();
        notify();
        this.notifyAll();
    }

    void nulls(String a, String b, int c) {
        if (a.length() > 0 && a != null) {
            c++;
        }
        if (a.isEmpty() || a == null) {
            c++;
        }
        if (c > 1 && a.isEmpty() && c > 2 && null != a) {
            c++;
        }
        if (a.isEmpty() || c > 1 && b.isEmpty() && b != null) {
            c++;
        }
        if (a != null && a.length() > 0) {
            c++;
        }
        if (equals(a) && a != null) {
            c++;
        }
        if (a.length > 1 && (c > 1 && (a) != null)) {
            c++;
        }
        if ((a.isEmpty() || b.isEmpty()) && a != null) {
            c++;
        }
    }

    boolean ternary(boolean a, boolean b, Object o) {
        a = a ? true : b;
        a = a ? b : false;
        a = true ? a : b;
        o = a ? true : null;
        o = a ? null : (false);
        return a ? b : (true);
    }

    void unconditional(boolean p) {
        boolean a = true;
        boolean b = false;
        final boolean c = true;
        boolean d = true, e = false;
        Boolean f = true;
        if (true) {
            p = true;
        }
        if (!false) {
            p = true;
        }
        if (!!(true)) {
            p = true;
        }
        if (a) {
            p = true;
        }
        if (!b) {
            p = true;
        }
        if (c) {
            p = true;
        }
        if (d) {
            if (e) {
                p = true;
            }
        }
        if (f) {
            p = true;
        }
        if (true && p) {
            p = true;
        }
    }
}

interface Copy {
    Copy clone();

    default Mistakes clone(int a) {
        return null;
    }
}

final class Finalizers {
    protected final void finalize() {
    }

    static class Nested {
        protected final void finalize() {
        }

        void finalize(int a) {
        }
    }
}

enum EnumClone {
    A;

    public Object clone() {
        return null;
    }
}

class ArrayClone {
    protected int[] clone() {
        return null;
    }

    public java.util.List<ArrayClone> clone(String a) {
        return null;
    }
}

class QualifiedClone {
    public example.QualifiedClone clone() {
        return null;
    }
}

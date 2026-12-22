package flow;

class Fields {
    private int once;
    private int before;
    private int branch;
    private int both;
    private static int shared;
    private int call;
    private int afterCall;
    private int inLambda;
    private int inInner;
    private int unused;
    private int written;
    private int counted;
    private int increased;
    private int looped;
    private int guarded;
    private int locked;
    private int started = 1;
    private int inConstructor;
    private int leaked;
    private int viaThis;
    private int otherObject;
    @Deprecated private int old;
    private final int fixed = 1;
    int visible;
    private int short1;
    private int short2;
    private int inFor;

    Fields() {
        inConstructor = 1;
        System.out.println(inConstructor);
        leaked = 1;
        own();
        System.out.println(leaked);
    }

    void own() {
    }

    void a() {
        once = 1;
        System.out.println(once);
        System.out.println(before);
        before = 1;
        visible = 1;
        System.out.println(visible);
        old = 1;
        System.out.println(old);
    }

    void b(boolean p) {
        if (p) {
            branch = 1;
        }
        System.out.println(branch);
        if (p) {
            both = 1;
        } else {
            both = 2;
        }
        System.out.println(both);
    }

    static void c() {
        shared = 1;
        System.out.println(shared);
    }

    void d() {
        call = 1;
        own();
        int x = call;
        own();
        afterCall = 1;
        int y = afterCall + x;
        afterCall = y;
    }

    void e() {
        inLambda = 1;
        Runnable r = () -> System.out.println(inLambda);
        inInner = 1;
        new Object() {
            int f = inInner;
        };
        written = 1;
        counted++;
        int z = increased++;
    }

    void f(boolean q) {
        while (q) {
            looped = 1;
            System.out.println(looped);
        }
        try {
            guarded = 1;
            own();
        } finally {
            System.out.println(guarded);
        }
        synchronized (this) {
            locked = 1;
        }
        System.out.println(locked);
        started = 2;
        System.out.println(started);
        this.viaThis = 1;
        System.out.println(this.viaThis);
    }

    void g(boolean s) {
        if (s && (short1 = 1) > 0) {
            System.out.println(short1);
        }
        if (s || (short2 = 1) > 0) {
            System.out.println(short2);
        }
        for (inFor = 0; inFor < 3; inFor++) {
            System.out.println(inFor);
        }
    }

    private static class Inner {
        int hidden;

        void h() {
            hidden = 1;
            System.out.println(hidden);
        }
    }

    record Point(int px, int py) {
        private static int cache;

        Point {
            cache = px;
            px = cache;
        }
    }

    enum Color {
        RED, BLUE;
        private int shade;

        void paint() {
            shade = ordinal();
            System.out.println(shade);
        }
    }
}

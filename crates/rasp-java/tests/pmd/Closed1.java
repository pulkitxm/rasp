package closed;

public class Closed1 {
    private Closed1() {
        super();
    }

    void run() {
        toString();
    }

    private static void hidden() {
        new Closed1();
    }

    static class Builder {
        int size() {
            return 1;
        }
    }
}

class Closed2 {
    static class Builder {
        Closed2 build() {
            return new Closed2();
        }
    }

    private Closed2() { }
}

class Closed3 {
    private Closed3() { }

    static class Child extends Closed3 { }
}

class Closed4 {
    private Closed4() { }

    static final int ONE = 1;
}

class Closed5 {
    private Closed5() { }

    Closed5(int one) { }
}

class Closed6 {
    @javax.inject.Inject
    private Closed6() { }
}

@lombok.Builder
class Closed7 {
    private Closed7() { }
}

@lombok.experimental.UtilityClass
class Closed8 {
    void open() { }
}

@lombok.experimental.UtilityClass
class Closed9 {
    private void hidden() { }
}

class Closed10 {
    private Closed10() { }

    private static class Builder {
        Closed10 build() {
            return new Closed10();
        }
    }
}

class Closed11 {
    private Closed11() { }

    static class Builder {
        private Closed11 build() {
            return new Closed11();
        }

        Runnable later(Object made) {
            return () -> {
                Object other = made;
                return;
            };
        }
    }
}

class Closed12 {
    private Closed12() { }

    enum Kind { A }

    static class Builder {
        Object build() {
            return new Object() {
                Closed12 make() {
                    return (null);
                }

                Closed12 other() {
                    return (new Closed12());
                }
            };
        }
    }
}

enum Closed13 {
    A;

    Closed13() { }
}

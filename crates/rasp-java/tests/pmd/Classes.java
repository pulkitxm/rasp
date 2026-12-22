package classes;

import java.io.IOException;

class Classes {
    private Classes() {
    }

    private static class Implicit {
    }

    private static class Extended {
    }

    static class Sub extends Extended {
    }

    static class Closed {
        private Closed() {
        }

        private Closed(int a) {
        }
    }

    static class Mixed {
        private Mixed() {
        }

        Mixed(int a) {
        }
    }

    static final class Done {
        private Done() {
        }
    }

    static class Anonymous {
        private Anonymous() {
        }

        static Anonymous of() {
            return new Anonymous() {
            };
        }
    }

    abstract static class Abstract {
        private Abstract() {
        }
    }

    static class Same extends Other.Same {
        private Same() {
        }
    }

    static class Qualified {
        private static class Deep {
        }
    }

    static class Outer extends Qualified.Deep {
    }

    void local() {
        class Local {
            private Local() {
            }
        }
    }

    enum Kind {
        ONE;

        private Kind() {
        }
    }

    static class Copy implements Cloneable {
        @Override
        public Object clone() {
            return new Copy();
        }
    }

    static final class FinalCopy implements Cloneable {
        @Override
        public Object clone() {
            return new FinalCopy();
        }
    }

    static class LambdaCopy implements Cloneable {
        @Override
        public Object clone() {
            java.util.function.Supplier<Object> s = () -> new LambdaCopy();
            return s.get();
        }
    }

    static class Named extends Object {
        public boolean equals(Named o) {
            return true;
        }

        public boolean equals(Object a, int b) {
            return true;
        }

        public boolean equal(Object a) {
            return true;
        }

        public int equals(int a, int b) {
            return 1;
        }

        public boolean equals(int a, int b, int c) {
            return true;
        }
    }

    static class Full extends java.lang.Object {
        @Override
        public boolean equals(java.lang.Object o) {
            return true;
        }

        @Override
        public int hashCode() {
            return 1;
        }
    }

    void catches() {
        try {
            run();
        } catch (IOException e) {
            log(e, "a");
        } catch (IllegalStateException f) {
            log(f, "a");
        } catch (IllegalArgumentException | NullPointerException g) {
            log(g, "b");
        } catch (ArithmeticException h) {
            log(h, "b");
        } catch (ClassCastException e) {
            log(e, "c");
        } catch (java.lang.Error e) {
            this.e(e);
        } catch (Throwable t) {
            this.t(t);
        }
    }

    void multi() {
        try {
            run();
        } catch (IOException | Error e) {
            log(e, "a");
        } catch (final Exception e) {
            throw new IllegalStateException(e);
        }
    }

    void run() throws IOException {
        throw new IOException();
    }

    void log(Throwable t, String s) {
        t(t);
    }

    void e(Throwable t) {
        t(t);
    }

    void t(Throwable t) {
        System.out.println(t);
    }
}

package flow;

class Locks {
    private static Locks single;
    private static volatile Locks safe;
    private static Locks other;
    private static int count;
    private Locks own;
    private volatile Locks kept;

    Object doubled() {
        if (single == null) {
            synchronized (this) {
                if (single == null) {
                    single = new Locks();
                }
            }
        }
        return single;
    }

    Object isSafe() {
        if (safe == null) {
            synchronized (this) {
                if (safe == null) {
                    safe = new Locks();
                }
            }
        }
        return safe;
    }

    Object ownField() {
        if (this.own == null) {
            synchronized (this) {
                if (null == own) {
                    this.own = new Locks();
                }
            }
        }
        return own;
    }

    Object copied() {
        Locks c1 = kept;
        if (c1 == null) {
            synchronized (this) {
                c1 = kept;
                if (c1 == null) {
                    kept = new Locks();
                    c1 = kept;
                }
            }
        }
        return c1;
    }

    Object copiedWrong() {
        Locks c2 = own;
        if (c2 == null) {
            synchronized (this) {
                if (c2 == null) {
                    c2 = new Locks();
                }
            }
        }
        return c2;
    }

    Object twoTargets() {
        if (own == null) {
            synchronized (this) {
                if (own == null) {
                    own = new Locks();
                    count = 1;
                }
            }
        }
        return own;
    }

    Object twoReturns() {
        if (own != null) {
            return own;
        }
        synchronized (this) {
            if (own == null) {
                own = new Locks();
            }
        }
        return own;
    }

    static Locks lazy() {
        if (single == null) {
            single = new Locks();
        }
        return single;
    }

    static synchronized Locks locked() {
        if (single == null) {
            single = new Locks();
        }
        return single;
    }

    static Locks inside() {
        synchronized (Locks.class) {
            if (single == null) {
                single = new Locks();
            }
        }
        return single;
    }

    static Locks elsewhere() {
        if (single == null) {
            other = new Locks();
        }
        if (Locks.other == null) {
            return null;
        }
        if (null != single) {
            count += 1;
        }
        if (count == 0) {
            single = null;
        }
        return other;
    }

    static void ternary() {
        single = single == null ? new Locks() : single;
        other = single == null ? new Locks() : other;
        other = (other != null) ? other : new Locks();
    }

    Locks instance() {
        if (own == null) {
            own = new Locks();
        }
        return own;
    }

    static class NewOne {
        private static NewOne field;

        static NewOne getInstance() {
            return new NewOne();
        }

        static NewOne getInstance(int a) {
            NewOne n1 = new NewOne();
            return n1;
        }

        static NewOne getInstance(long a) {
            NewOne n2 = field;
            if (n2 == null) {
                field = n2 = new NewOne();
            }
            return n2;
        }

        static NewOne getInstance(short a) {
            NewOne n3;
            n3 = field = new NewOne();
            return n3;
        }

        static NewOne getInstance(byte a) {
            NewOne n4 = null;
            if (a > 1) {
                n4 = (NewOne) new NewOne();
            }
            return n4;
        }

        static NewOne getInstance(char a) {
            NewOne n5 = field;
            return n5;
        }

        static NewOne getInstance(float a) {
            return field == null ? new NewOne() : field;
        }

        static NewOne getInstance(NewOne a7) {
            a7 = new NewOne();
            return a7;
        }

        static NewOne getInstance(double a) {
            NewOne n8 = a > 1 ? field : new NewOne();
            return (n8);
        }

        static void getInstance(boolean a) {
            new NewOne();
        }

        static Runnable getInstance(String a) {
            return () -> new NewOne();
        }
    }

    boolean conditions(Object o1, Object o2, boolean b1) {
        boolean r1 = o1 != null && o1 instanceof String;
        r1 = o1 instanceof String && o1 != null;
        r1 = o1 == null || !(o1 instanceof String);
        r1 = o1 == null && o1 instanceof String;
        r1 = o1 != null || o1 instanceof String;
        r1 = null != o1 && b1 && o1 instanceof String;
        r1 = o1 != null && o1.equals("a") && o1 instanceof String;
        r1 = o1 != null && !(o1 instanceof String);
        r1 = o1 != null && o2 instanceof String;
        r1 = (o1 != null) && (o1 instanceof String);
        r1 = o1 != null && (b1 && o1 instanceof String);
        r1 = o1 != null && (b1 || o1 instanceof String);
        r1 = !(o1 == null) && o1 instanceof String;
        r1 = !(o1 != null) || !(o1 instanceof String);
        r1 = o1 != null && o1 instanceof String && o1 instanceof Comparable;
        r1 = this.own != null && this.own instanceof Cloneable;
        r1 = this.own != null && own instanceof Cloneable;
        r1 = own != null && this.own instanceof Cloneable;
        r1 = own != null && own instanceof Cloneable;
        r1 = own.own != null && own.own instanceof Cloneable;
        r1 = own.getOne() != null && own.getOne() instanceof Cloneable;
        r1 = own.one() != null && own.one() instanceof Cloneable;
        r1 = o1 != null && o1 != null && o1 instanceof String;
        r1 = o1 != null && o2 != null && o1 instanceof String && o2 instanceof String;
        r1 = o1 != null && o1.hashCode() > 1 && o1 != null && o1 instanceof String;
        return r1 && o1 != null && !(o1 instanceof String) && o1.hashCode() > 0 && o1 instanceof Object;
    }

    Locks getOne() {
        return own;
    }

    Locks one() {
        return own;
    }
}

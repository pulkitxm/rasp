class Base {
    int jump(int size) { return size; }
    int leap(int size) { return size; }
}

class Loud extends Base {
    int a = 1234567;

    public Loud(int size) { size = 2; }

    Loud(long size) { size = 2; }

    public Loud(int size, int b) { size = 2; }

    void of(int c) { c = 2; return; }

    void go(int setting) { setting = 2; }

    void setA(int value) { value = 2; }

    void setB(int value) { value = 2; }

    int jump(int size) { return super.jump(size); }

    int leap(int size) { return super.leap(size); }

    class In { int d; }

    class Inner { int e; void f() { Object g = new Object() { int h; }; } }

    enum En { ONE; void go() { } }
}

class Quiet {
    int i;
    Quiet(int size) { size = 1; }
}

class Hop extends Base {
    int leap(int size) { return super.leap(size); }
}

class A { interface B { int c = 1; } }

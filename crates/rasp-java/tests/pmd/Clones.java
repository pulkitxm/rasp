package t;
class Clones {
  public Object clone() {
    class L { Object f() { return null; } }
    throw new RuntimeException("x");
  }
  static class B {
    public Object clone() throws CloneNotSupportedException {
      class L { Object f() { return null; } }
      throw new CloneNotSupportedException();
    }
  }
  static class C {
    public Object clone() throws CloneNotSupportedException {
      Runnable r = () -> { return; };
      Object o = new Object() { int f() { return 1; } };
      throw new CloneNotSupportedException();
    }
  }
  static class D {
    public Object clone() throws CloneNotSupportedException {
      throw new UnsupportedOperationException();
    }
  }
  static class E1 {
    public Object clone() throws CloneNotSupportedException {
      CloneNotSupportedException e = new CloneNotSupportedException();
      try { throw e; } catch (CloneNotSupportedException f) { throw f; }
    }
  }
  static class F implements Cloneable {
    public Object clone() { return null; }
  }
  static class G<T extends F> extends F {
    public Object clone() { return null; }
    public Object clone(int i) { return null; }
    public static Object clone(String i) { return null; }
  }
  interface I { Object clone(); }
  interface J extends Cloneable { Object clone(); }
  enum K { A { Object clone(int k) { return null; } }; }
  record R(int a) { public Object clone() { return null; } }
  @interface M { }
  static class N extends Unknown { public Object clone() { return null; } }
  static class O implements Unknown2 { public Object clone() { return null; } }
  Object anon = new Object() { public Object clone() { return null; } };
  static class P { protected abstract Object clone(); }
  static class Q { protected Object clone() { throw null; } }
  static class S { protected Object clone() { throw new my.CloneNotSupportedException(); } }
}

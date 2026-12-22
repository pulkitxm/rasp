package t;

import java.util.*;
import lombok.Data;
import lombok.EqualsAndHashCode;

class Overrides {
  public boolean equals(Object o) { return true; }

  static class A { public int hashCode() { return 1; } }
  static class B { public int hashCode() { return 1; } public boolean equals(Object o) { return true; } }
  static class C { public int hashCode(int i) { return 1; } public boolean equals(Object o) { return true; } }
  static class D { public boolean equals(D o) { return true; } }
  static class E { public boolean equals(D o) { return true; } public int hashCode() { return 1; } }
  static class F { public static boolean equals(Object o) { return true; } public int hashCode() { return 1; } }
  static class G { public static int hashCode() { return 1; } }
  static class H { public boolean equals(Object... o) { return true; } }
  static class I { public boolean equals(java.lang.Object o) { return true; } }
  static class J { public boolean equals(Object o, Object p) { return true; } }
  static class K<T> { public boolean equals(T o) { return true; } }
  interface L { boolean equals(Object o); }
  enum M { ONE { public boolean equals(Object o) { return true; } }; public int hashCode2() { return 1; } }
  record N(int i) { public boolean equals(Object o) { return true; } }
  record O(int i) { public int hashCode() { return 1; } }
  Object anonymous = new Object() { public boolean equals(Object o) { return true; } };
  Object anonymous2 = new Comparable<String>() {
    public boolean equals(Object o) { return true; }
    public int compareTo(String s) { return 1; }
  };
  Object anonymous3 = new Comparable<String>() { public int compareTo(String s) { return 1; } };
  @interface P { }
  static abstract class Q { public abstract boolean equals(Object o); }
  static class Q2 extends missing.Base { public boolean equals(Object o) { return true; } }
  static class Q3 implements missing.Face { public boolean equals(Object o) { return true; } }
  static class Q4 { public int hashCode; Object equals; }
  static class Q5 { boolean equals(Object[] o) { return true; } boolean equals(Object o[], int k) { return true; } }
  static class Q6 { class Object { } boolean equals(Object o) { return true; } }

  static class R implements Comparable<R> { public int compareTo(R r) { return 0; } }
  static class S implements Comparable<S> {
    public int compareTo(S r) { return 0; }
    public boolean equals(Object o) { return true; }
  }
  static class T implements Comparable<T> {
    public int compareTo(T r) { return 0; }
    public int hashCode() { return 1; }
  }
  static class U implements Comparable<U> {
    public int compareTo(U r) { return 0; }
    public int hashCode() { return 1; }
    public boolean equals(Object o) { return true; }
  }
  static abstract class V implements Comparable<V> { }
  static class W extends V { public int compareTo(V r) { return 0; } }
  static class X extends R { public boolean equals(Object o) { return true; } }
  record Y(int i) implements Comparable<Y> { public int compareTo(Y r) { return 0; } }
  record Z(int i) implements Comparable<Z> {
    public int compareTo(Z r) { return 0; }
    public boolean equals(Object o) { return true; }
  }
  enum AA { ONE; public int compareTo2(AA a) { return 1; } }
  @Data static class AB implements Comparable<AB> { public int compareTo(AB r) { return 0; } }
  @EqualsAndHashCode static class AC implements Comparable<AC> { public int compareTo(AC r) { return 0; } }
  @lombok.Value static class AD implements Comparable<AD> { public int compareTo(AD r) { return 0; } }
  @Data static class AE implements Comparable<AE> {
    public int compareTo(AE r) { return 0; }
    public boolean equals(Object o) { return true; }
  }
  @Value static class AF implements Comparable<AF> { public int compareTo(AF r) { return 0; } }
  interface AG extends Comparable<AG> { default int compareTo(AG r) { return 0; } }
  static class AH implements Comparable { public int compareTo(Object r) { return 0; } }
  static class AI implements Comparable<AI> {
    public Integer compareTo(AI r, int k) { return 0; }
    public int compareTo(AI r) { return 0; }
    public int compareTo(String r) { return 0; }
  }
  static class AJ implements Comparable<AJ> { public static int compareTo(AJ r) { return 0; } }
  static class AK implements Comparable<AK> { public long compareTo(AK r) { return 0; } }
  static class AL implements java.util.concurrent.Delayed { public int compareTo(java.util.concurrent.Delayed r) { return 0; } }
  void local() {
    class Local { public boolean equals(Object o) { return true; } }
    class Local2 implements Comparable<Local2> { public int compareTo(Local2 o) { return 1; } }
  }
}

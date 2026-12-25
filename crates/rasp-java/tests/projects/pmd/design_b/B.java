package org.example.beans;
import java.util.*;
class B1 implements java.io.Serializable { private String a; private final String b; int c; static int st; transient int tr; private boolean on; Boolean boxed; private boolean on2; List<String> l; List<Integer> l2; int[] arr; String aB; int Up;
  B1() {} String getA() { return a; } int getB() { return 1; } boolean getOn() { return on; } boolean isOn2() { return on2; } Boolean getBoxed() { return boxed; } void setA(String x) {} List<String> getL() { return l; } List<String> getL2() { return l; } int[] getArr() { return arr; } int getArr(int i) { return 1; } void setArr(int[] a) {} void setArr(int i, long v) {} long getArr(long z) { return 1; } String getAB() { return ""; } void getC() {} void setC(int a, int b, int c) {} void setC(String... s) {} String getZz() { return ""; } void setZz(int x) {} void getYy() {} void setYy(int x) { } String getSame() { return ""; } void setSame(String s) {} String get() { return ""; } void set(int i) {} boolean is() { return true; } String issue() { return ""; } String getter() { return ""; } void settle(Integer x) { } }
class B2 { B2(int a) {} private int x; Unknown u; Unknown getU() { return u; } Other getOther() { return null; } void setOther(Other2 o) { } @Deprecated String s; @Deprecated Object getS() { return s; } int m[]; int[] getM() { return m; } int getN()[] { return m; } void setN(int[] n) {} void setN(int i, String s) {} T1<String> t; T1<Integer> getT() { return null; } class T1<T> { } }
interface B3 { int X = 1; String getY(); void setY(int z); class In { int q; } }
abstract class B4 { protected B4() {} B4(int a) {} int a, b; public abstract int getA(); public abstract void setA(int a); static int getB() { return 1; } static void setB(int b) {} }
@lombok.Data class B5 { B5(int z) {} int a; }
@lombok.Getter class B6 { int a; } @lombok.Setter class B7 { int a; final int b = 1; } @lombok.Getter @lombok.Setter class B8 { int a; }
class B9 { @lombok.Getter int a; @lombok.Setter int b; @lombok.Getter @lombok.Setter int c, d; }
enum B10 { A; int x; } record B11(int a) { } @interface B12 { }
class B13 extends B1 { Object o = new Object() { int z; }; void m() { class Loc { int l; } } int a, A; String getA() { return ""; } }
class B14 extends Unk { @org.jetbrains.annotations.Nullable String n; @org.jetbrains.annotations.Nullable Integer getN() { return 1; } @Deprecated int @Deprecated [] k; int getK() { return 1; } Map.Entry<String, ? extends Number> e; int getE() { return 1; } char ßa; }

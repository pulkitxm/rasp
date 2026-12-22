package p;
class Fin {
  protected void finalize() throws Throwable { super.finalize(); }
  void a() throws Throwable { finalize(); this.finalize(); super.finalize(); new Object() { void q() throws Throwable { super.finalize(); } }; }
}
class Fin2 { public void finalize() throws Throwable { int a = 1, b = 2; } void finalize(int a) { } static void finalize(String s) {} }
class Fin3 { void finalize() throws Throwable { try { x(); } finally { super.finalize(); } } void x() {} }
class Fin4 { protected void finalize() throws Throwable { try { x(); } finally { if (true) super.finalize(); } } void x() {} }
class Fin5 { protected void finalize() throws Throwable { Runnable r = () -> { try { super.finalize(); } catch (Throwable t) {} }; return; } }
class Fin6 { protected int finalize() { return 1; } private void finalize(int... a) {} }
class Fin7 { protected void finalize() { } }
class Fin8 { protected void finalize() throws Throwable { ; } class In { protected void finalize() throws Throwable { Fin8.super.toString(); super.finalize(); } } }
interface Fin9 { void finalize(); default void finalize(String a) {} }
enum FinA { A { protected void finalizer() {} }; void m(Fin7 f, Object o) throws Throwable { f.finalize(); } static { new Fin7().finalize(); } }
class FinB { protected void finalize() throws Throwable { if (super.finalize()) { } } }
class FinC { protected void finalize() throws Throwable { { super.finalize(); } } FinC() throws Throwable { super.finalize(); } { super.finalize(); } }
class FinD { protected void finalize() throws Throwable { class L { L() throws Throwable { super.finalize(); } } Object o = new Object() { { super.finalize(); } int f = 1; }; super.finalize(); } }
class FinE { protected void finalize() throws Throwable { try (java.io.Closeable c = null) { } finally { } } }
abstract class FinF { protected abstract void finalize() throws Throwable; protected synchronized final void finalize(long a) {} }
record FinG(int a) { protected void finalize() { final int x = 1; } }

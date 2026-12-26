package p;
import java.util.*;
import java.util.concurrent.*;
class Mis {
  void a(@A({}) Thread a, final @A Thread... b) { @A Thread c = null; @A Thread d = new Thread(), e
      = new Thread(); Thread f =
        null, g = c; Thread h = (new
          Thread()); Thread i = foo(new Thread()); Thread j = new
          Thread(), k = new Thread(); ExecutorService l =
          Executors.newCachedThreadPool(); Thread n = (Thread) null, o = new MyT("") {}; for (Thread q =
          new Thread(), r = null; ; ) {} }
  Thread foo(Thread x) { return x; } class MyT extends Thread { MyT(String s) { super(s); } class In { void z() { MyT.this.run(); MyT.super.run(); super.toString(); Mis.MyT.this.run(); Object o = Mis.MyT.class; p.Mis.MyT y; } } }
  Map<String, Thread>.Entry<String, Thread> e1; Map.Entry<Thread, Thread> e2; List<Thread[]> e3; Class<? super Thread> e4; Callable<Thread> e5 = () -> new Thread(); Object e6 = (Runnable & Comparable<Thread>) null; Thread.UncaughtExceptionHandler e7 = (t, e) -> {}; Thread.Builder.OfVirtual e8;
  void b(Mis this, Object o) { Threads: for (;;) break Threads; switch (o) { case Thread t when t.isAlive() -> {} case Rx(Thread u, var v) -> {} default -> {} } if (o instanceof Rx(var u, Thread v)) {} Collections.<Thread>emptyList(); new ArrayList<@A Thread>(); this.<ExecutorService>gen().submit(null); Mis.<Thread>st(); }
  <T extends ExecutorService & Runnable> T gen() { T t = null; t.shutdown(); t.run(); return null; } static <T> void st() {} record Rx(Thread a, Object b) {} @interface A { Class<?>[] value() default Thread.class; }
  void c(ScheduledThreadPoolExecutor x, ForkJoinPool y, ExecutorService[] z) { x.shutdown(); y.shutdown(); z[0].shutdown(); z.clone(); ForkJoinPool.commonPool().shutdown(); ForkJoinPool.commonPool(); Executors.callable(null); java.util.concurrent.Executors.newCachedThreadPool(); Thread.currentThread().
     getContextClassLoader(); java.lang.Thread.currentThread().getContextClassLoader(); java.lang.Thread.currentThread().getName(); Thread.currentThread().getContextClassLoader().toString(); Thread.currentThread(); foo(Thread.currentThread()).getContextClassLoader(); Optional.of(Thread.currentThread()); }
  @Override @SuppressWarnings("PMD.DoNotUseThreads") public String toString() { return new Thread().toString(); }
  Object aa(boolean b) { StringBuilder s = new StringBuilder(1); s = new StringBuilder(s = new StringBuilder(2)).append("abcdefghijklmnopqrst"); (s = new StringBuilder(1)).append("abc"); StringBuilder q = s; q.append("x").append("y"); s = q; s.append("k" + -5 + "z"); s.append(-5); s.append('\'').append("\\"); s.append(1 - 2); s.append(1 == 2); s.append("a" + (b ? 1 : 2)); s.append(new char[3]); s.append(new char[] {'a'}, 0, 1); s.append(String.class); s.append(Mis::new); s.append((Object) "aaa"); s.append((char) 'a'); s.append((Character) 'a'); s.append((String) null); s.append(((("x")))); s.append(5 + "a" + 1.5f + 1e7 + 1e-3 + 100000000L + true + 'c' + null); return s; }
  Object bb() { StringBuilder s = new StringBuilder(2); try { s.append("abc"); } finally { s.append("d").append("e"); } s.append("f"); lab: s.append("g"); lab2: { s.append("h"); } s.append("i"); assert s.append("j") == null : s.append("k").append("l"); s.append("m"); return s.append("n").append("o"); }
  Mis(StringBuilder s) { this(s.append("a").append("b"), s.append("c")); s.append("e"); s.append("f"); } Mis(Object a, Object b) {} StringBuilder sx = null; { sx = new StringBuilder(1); sx.append("abc"); this.sx.append("d"); this.sx.append("e").append("f"); }
  int sw(Object o, int i, Boolean bo, TimeUnit tu, Thread.State ts) { switch (bo) { case true -> {} default -> {} } switch (tu) { case DAYS -> {} } switch (i) { case 1 -> {} default -> {} case 2 -> {} } switch (o) { case Integer q -> {} case String s when s.length() > 1 && !s.isEmpty() -> {} case CharSequence s -> {} default -> {} } return switch (i) { case 1, 2 -> 1; default -> throw new IllegalStateException(); }; }
}
sealed abstract class Shape { static final class C extends Shape {} static final class D extends Shape {} int f(Shape s) { return switch (s) { case C c -> 1; case D d -> 2; }; } }

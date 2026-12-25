package p;
import java.util.*;
import java.util.concurrent.*;
class Threads<T extends Thread> extends Thread implements Runnable {
  Thread a; Thread b = new Thread(); Thread c = new Thread(), d = null; Thread e =
     new Thread(); Thread[] f; Thread g[] = {}; List<Thread> h = new ArrayList<Thread>(); List<? extends Thread> i; MyT j = new MyT(); T k;
  Thread.State l = Thread.State.NEW; Object m = Thread.class; ExecutorService n = Executors.newFixedThreadPool(1), o; ScheduledExecutorService q = null; java.lang.Thread r; Thread s = make(); Runnable t = new Thread(); Object u = (Thread) null;
  List<@Deprecated Thread> v; java.lang.@Deprecated Thread w; Executor x = Executors.newCachedThreadPool(); Thread y[] = null, z = new MyT();
  static class MyT extends Thread { public void run() { super.run(); } void run(int i) {} }
  Thread make() throws ThreadDeath { Thread.currentThread().getContextClassLoader(); Thread.currentThread().getName(); (Thread.currentThread()).getContextClassLoader(); Thread.onSpinWait(); Thread.sleep(1); n.submit(this); n.submit(() -> {}).cancel(true); Executors.newCachedThreadPool().shutdown(); (n).shutdown(); currentThread().getContextClassLoader(); Threads.this.start(); super.start(); Runnable z = Thread::new; Runnable zz = Thread::yield;
    Thread loc = new Thread(() -> {}), l2; for (Thread t2 = new Thread(); ; ) { break; } for (Thread t3 : f) {} try (ExecutorService es = Executors.newCachedThreadPool()) {} catch (Exception ex) {}
    boolean bb = z instanceof Thread; if (z instanceof Thread tt) {} return new Thread() { @Override public void run() {} public void run(int x) {} }; }
  public void run() {}
  <Q extends Thread> Q gen(Q q, Thread... ts) { return q; }
  @Override public synchronized void start() {} private static synchronized <T> T st() { synchronized (this) { synchronized (Thread.class) {} } return null; } synchronized Threads() {}
}
interface TI extends Runnable { void run(); }
enum TE { A { public void run() {} }; void run() {} }
record TR(Thread t) { void run() {} }
class TRR implements Runnable { public void run() { Runnable r = new Runnable() { public void run() {} }; new Thread(r) { public void run() { ExecutorService.class.getName(); } }; } }
class Maps {
  Map a = new HashMap(); Map<String, String> b = new HashMap<>(), c = new ConcurrentHashMap<>(), d; HashMap e = new HashMap(); Map f = (new TreeMap()); Map g = Collections.emptyMap(); Map h[] = new Map[0]; Map i = new Unk(); Map j = new HashMap() {}; ConcurrentMap k = new ConcurrentHashMap();
  final java.util.Map<List<List<String>>, List<String>> l = new HashMap<List<List<String>>, List<String>>() {{ put(null, null); }};
  void f(Map p) { Map q = new java.util.concurrent.ConcurrentSkipListMap(), r = new HashMap(1); for (Map s = new HashMap(); ; ) {} }
  Map m = null; { m = new HashMap(); Map n = m == null ? new HashMap() : new HashMap(); var o = new HashMap(); }
}
class Single {
  private static Single s; private Single t; private static final java.text.SimpleDateFormat F = new java.text.SimpleDateFormat(); static java.text.Format G; private static java.text.NumberFormat[] H;
  static Single a() { if (s == null) { s = new Single(); } return s; }
  Single b() { if (t == null) { t = new Single(); } if (this.t == null) this.t = null; t = t == null ? new Single() : t; return t; }
  synchronized Single c() { if (t == null) { t = new Single(); } return t; }
  Single d() { synchronized (this) { if (t == null) t = null; } if (t == null) { synchronized (this) { t = null; } } return t; }
  static synchronized String e() { return F.format(null); } synchronized String f() { return F.format(null); } String g() { synchronized (F) { F.format(null); } G.format(F); synchronized (this) { return (F).format(null); } } static { F.format(null); } static synchronized void h() { Runnable r = () -> F.format(null); new Object() { void x() { F.format(null); } }; }
}
class Sing2 { int n; Object o; record R(Object z) { R { if (z == null) z = 1; } void f() { if (z == null) { int q = 1; } } } void g(Sing2 x) { if (x.o == null) x.o = new Object(); } }

interface I { int K = 1; void f(int a); default int g() { return -K; } }
record R(int a, String b) { R { a++; } static { new R(1, "x") { }; } }
@interface N { int v() default 3; }
class Z { int h(Object o) { return switch (o) { case Integer i when i > 3 -> 1; case R(var q, String w) -> { yield 2; } default -> 0; }; } void t() { try (var a = b; c) { a.b().c(d -> d + 1); } catch (E | F e) { throw e; } finally { } lab: while (true) { do { break lab; } while (x != y); } synchronized (this) { assert a : b; } int[] z = {1, 2, }, w[] = new int[3][]; x = a ? b : c; List<? super T> l = (List<T>) A::new; ; } }

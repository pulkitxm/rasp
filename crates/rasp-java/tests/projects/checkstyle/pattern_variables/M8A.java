class A { void f() {
  if (x instanceof B a) { }
  if (x instanceof B a) { a = 1; }
  if (x instanceof B a) { a++; }
  if (x instanceof B a) { ++a; }
  if (x instanceof B a) { a += 1; }
  if (x instanceof B a) { a.b = 1; }
  if (x instanceof B a) { a[0] = 1; }
  if (x instanceof B a) { this.a = 1; }
  if (x instanceof B a) { (a) = 1; }
  if (x instanceof B a) { b = a = 1; }
  if (x instanceof B a) { b = a; }
  if (x instanceof B a) { while (b) { a = 1; } }
  if (x instanceof B a) { new Z() { void m() { a = 1; } }; }
  if (x instanceof B a) { new Z() { int a; void m() { a = 1; } }; }
  if (x instanceof B a) { f(b -> a = 1); }
  if (x instanceof B a) { f(b -> { a = 1; }); }
  if (x instanceof B a) { f(a = 1); }
  if (x instanceof B a) a = 1;
  if (x instanceof B a) { } a = 1;
  if (x instanceof B a) { } else { a = 1; }
  if (x instanceof B a) { } else if (y) { a = 1; }
  if (!(x instanceof B a)) { return; } a = 1;
  if (!(x instanceof B a)) { a = 1; }
  if (!(x instanceof B a)) { return; } { a = 1; }
  if (!(x instanceof B a)) { } else { a = 1; }
  if (x instanceof B a && (a = 1) > 0) { }
  if (x instanceof B a && y) { a = 1; }
  if (x instanceof final B a) { a = 1; }
  if (x instanceof final B a) { }
  if (x instanceof B(var a, C b)) { a = 1; }
  if (x instanceof B(var a, C(D b))) { b = 1; }
  if (x instanceof B(final var a, C b)) { }
  while (x instanceof B a) { a = 1; }
  while (!(x instanceof B a)) { } a = 1;
  do { a = 1; } while (x instanceof B a);
  do { } while (!(x instanceof B a)); a = 1;
  for (; x instanceof B a; ) { a = 1; }
  for (; x instanceof B a; a = 1) { }
  boolean b = x instanceof B a && (a = 1) > 0;
  b = x instanceof B a ? a = 1 : 2;
  b = !(x instanceof B a) ? 1 : (a = 2);
  return x instanceof B a && (a = 1) > 0;
  switch (x) { case B a -> a = 1; }
  switch (x) { case B a -> { a = 1; } }
  switch (x) { case B a -> { } }
  switch (x) { case B a: a = 1; }
  switch (x) { case B a: { a = 1; } case C c: a = 1; }
  switch (x) { case B a -> { } case C a -> { a = 1; } }
  switch (x) { case B a when (a = 1) > 0 -> { } }
  switch (x) { case B(int a) -> a = 1; }
  if (x instanceof B a) { a = 1; a = 2; }
  if (x instanceof B a) { if (x instanceof C b) { a = 1; b = 1; } }
  if (x instanceof B a) { } if (x instanceof C a) { a = 1; }
  if (x instanceof B a) { a = 1; } if (x instanceof C a) { }
  if (x instanceof B _) { }
  if (x instanceof B(_)) { }
  if (x instanceof B(var _)) { }
  if (y) { if (x instanceof B a) { } a = 1; }
  if (x instanceof B a || y) { a = 1; }
  { if (x instanceof B a) { } } a = 1;
  f(x instanceof B a); a = 1;
  f(x instanceof B a && (a = 1) > 0);
  assert x instanceof B a && (a = 1) > 0;
  f(y -> x instanceof B a && (a = 1) > 0);
  if (x instanceof B a) { x: a = 1; }
  if (x instanceof B a) { try { a = 1; } catch (E e) { a = 2; } }
  if (x instanceof @X B a) { }
  if (x instanceof @X final B a) { }
  if (x instanceof B a) { switch (y) { case 1: a = 1; case 2 : a = 2; } }
  if (x instanceof B a) { int a = 1; }
  if (x instanceof B a) { for (a = 1; ; ) { } for (; ; a++) { } }
  synchronized (x instanceof B a) { a = 1; }
  if (x instanceof B a) { a = a = 1; }
  if (y) { a = 1; } if (x instanceof B a) { }
  a = 1; if (x instanceof B a) { }
}
  boolean q = x instanceof B a && (a = 1) > 0;
  boolean r = x instanceof B a;
  A() { if (x instanceof B a) { a = 1; } }
  { if (x instanceof B a) { a = 1; } }
  void g(int a) { a = 1; if (x instanceof B c) { c = 1; } }
  int a = a = 1;
}

class A {
void m() { if (a) { }  }
void m() { if (a) { } else { } }
void m() { if (a) { } else if (b) { } }
void m() { while (a) { } }
void m() { do { } while (a); }
void m() { for (;;) { } }
void m() { for (A z : b) { } }
void m() { switch (a) { case 1: case 2: break; default: } }
void m() { switch (a) { case 1, 2, 3: break; case 4: } }
void m() { switch (a) { case 1 -> x(); case 2, 3 -> x(); default -> x(); } }
void m() { switch (a) { default: } }
void m() { switch (a) { default -> x(); } }
void m() { x = switch (a) { case 1 -> 1; default -> 2; }; }
void m() { switch (a) { case A z when b && c -> x(); case B z -> x(); case null, default -> x(); } }
void m() { switch (a) { case A z when b: case B z when c || d: } }
void m() { switch (a) { case R(A z, B y) -> x(); } }
void m() { try { } catch (E e) { } catch (F e) { } finally { } }
void m() { try (A z = b) { } }
void m() { x = a ? 1 : 2; }
void m() { x = a ? b ? 1 : 2 : 3; }
void m() { x = a && b || c; }
void m() { x = a & b | c ^ d; }
void m() { f(y -> a && b); }
void m() { f(() -> { if (a) { } }); }
void m() { new Object() { void m() { if (a) { } } }; }
void m() { new Object() { { if (a) { } } }; }
void m() { class L { void m() { if (a) { } } } }
void m() { class L { int z = a ? 1 : 2; } }
void m() { class L { L() { if (a) { } } } }
void m() { synchronized (a) { } }
void m() { lab: a(); }
void m() { assert a && b; }
void m() { assert a : b; }
void m() { throw a; }
void m() { return a && b; }
void m() { return; }
void m() { x = !a; }
void m() { break; }
void m() { int z = a ? 1 : 2, y = b ? 1 : 2; }
void m() { switch (a) { case 1: if (b) { } case 2: while (c) { } } }
void m() { switch (a && b) { case 1: } }
void m() { switch (a) { case 1: switch (b) { case 1: case 2: } case 2: } }
void m() { { if (a) { } } }
void m() { ; }
void m() { x(); }
void m() { int z; }
void m() { if (a && b) { if (c) { } } else { while (d || e) { } } }
void m() { yield a ? 1 : 2; }
}

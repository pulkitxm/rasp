class A1 { void t() { if (x) { } else { int v = 1; v = 2; } } }
class A2 { void t() { if (x) { } else { int v = 1; if (x) { } else { v = 2; } } } }
class A3 { void t() { for (int v : x) { v = 1; } } }
class A4 { void t() { for (int v : x) { if (x) { } else { v = 1; } } } }
class A5 { void t() { for (int v : x) { if (x) { } else { v = 1; v = 1; } } } }
class A6 { void t() { for (int v : x) { if (x) { v = 1; } else { v = 1; } } } }
class A7 { void t() { if (x) { } else { for (int v : x) { v = 1; } } } }
class A8 { void t() { if (x) { } else { for (int v : x) { v = 1; v = 1; } } } }
class A9 { void t() { if (x) { } else { for (int v : x) { if (x) { v = 1; } else { v = 1; } } } } }
class A10 { void t() { if (x) { } else { for (int v : x) { if (x) { v = 1; v = 1; } else { v = 1; } } } } }
class A11 { void t() { if (x) { } else { for (int v : x) { if (x) { v = 1; } v = 1; } } } }
class A12 { void t() { if (x) { } else { for (int v : x) { while (x) { v = 1; } } } } }
class A13 { void t() { if (x) { } else { for (int v : x) v = 1; } } }
class A14 { void t() { if (x) { } else { for (int v : x) if (x) { v = 1; throw y; } else { v = 1; } } } }
class A15 { void t() { if (x) { } else { for (int v : x) if (x) { v = 1; throw y; } else { v = 1; v = 1; } } } }
class A16 { void t() { switch (x) { case 1: for (int v : x) { v = 1; } } } }
class A17 { void t() { switch (x) { case 1: for (int v : x) { v = 1; break; } } } }
class A18 { void t() { switch (x) { case 1 -> { for (int v : x) { v = 1; v = 1; } } } } }
class A19 { void t() { if (x) { } else { try { } catch (E v) { v = 1; } } } }
class A20 { void t() { if (x) { } else { try { } catch (E v) { v = 1; v = 1; } } } }
class A21 { void t() { try { } catch (E v) { if (x) { } else { v = 1; } } } }
class A22 { void t() { try { } catch (E v) { if (x) { } else { v = 1; v = 1; } } } }
class A23 { void t() { switch (x) { case 0: try { } catch (E v) { v = 1; } } } }
class A24 { void t() { class L { void m(int v) { if (x) { v = 1; } else { } } } } }
class A25 { void t() { class L { void m(int v) { if (x) { } else { v = 1; } } } } }
class A26 { void t() { class L { void m(int v) { if (x) { } else { v = 1; v = 1; } } } } }
class A27 { void t() { if (x) { } else { new L() { void m(int v) { v = 1; } }; } } }
class A28 { void t() { if (x) { } else { new L() { void m(int v) { v = 1; v = 1; } }; } } }
class A29 { void t() { if (x) { } else { new L() { void m(int v) { if (x) { v = 1; } else { v = 1; } } }; } } }
class A30 { void t() { if (x) { } else { new L() { L(int v) { v = 1; } }; } } }

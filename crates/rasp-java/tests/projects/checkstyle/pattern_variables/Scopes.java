class A1 { void t() { if (!(x instanceof B a)) { return; } while (y) { a = 1; } } }
class A2 { void t() { if (!(x instanceof B a)) { return; } while ((a = 1) > 0) { } } }
class A3 { void t() { if (!(x instanceof B a)) { return; } do { a = 1; } while (y); } }
class A4 { void t() { if (!(x instanceof B a)) { return; } for (;;) { a = 1; } } }
class A5 { void t() { if (!(x instanceof B a)) { return; } for (;;) a = 1; } }
class A6 { void t() { if (!(x instanceof B a)) { return; } for (C c : d) { a = 1; } } }
class A7 { void t() { if (!(x instanceof B a)) { return; } try { a = 1; } finally { } } }
class A8 { void t() { if (!(x instanceof B a)) { return; } try { } catch (E e) { a = 1; } } }
class A9 { void t() { if (!(x instanceof B a)) { return; } try { } finally { a = 1; } } }
class A10 { void t() { if (!(x instanceof B a)) { return; } f(a = 1); } }
class A11 { void t() { if (!(x instanceof B a)) { return; } b = a = 1; } }
class A12 { void t() { if (!(x instanceof B a)) { return; } int c = a = 1; } }
class A13 { void t() { if (!(x instanceof B a)) { return; } int c = 1, d = a = 1; } }
class A14 { void t() { if (!(x instanceof B a)) { return; } return a = 1; } }
class A15 { void t() { if (!(x instanceof B a)) { return; } throw a = c; } }
class A16 { void t() { if (!(x instanceof B a)) { return; } assert (a = 1) > 0; } }
class A17 { void t() { if (!(x instanceof B a)) { return; } switch (y) { case 1: a = 1; } } }
class A18 { void t() { if (!(x instanceof B a)) { return; } switch (y) { case 1 -> a = 1; } } }
class A19 { void t() { if (!(x instanceof B a)) { return; } switch (y) { case 1 -> { a = 1; } } } }
class A20 { void t() { if (!(x instanceof B a)) { return; } switch (a = 1) { } } }
class A21 { void t() { if (!(x instanceof B a)) { return; } synchronized (y) { a = 1; } } }
class A22 { void t() { if (!(x instanceof B a)) { return; } l: a = 1; } }
class A23 { void t() { if (!(x instanceof B a)) { return; } l: { a = 1; } } }
class A24 { void t() { if (!(x instanceof B a)) { return; } f(b -> a = 1); } }
class A25 { void t() { if (!(x instanceof B a)) { return; } f(b -> { a = 1; }); } }
class A26 { void t() { if (!(x instanceof B a)) { return; } class L { int b = a = 1; } } }
class A27 { void t() { if (!(x instanceof B a)) { return; } class L { void m() { a = 1; } } } }
class A28 { void t() { if (!(x instanceof B a)) { return; } x(); a = 1; } }
class A29 { void t() { if (!(x instanceof B a)) { return; } if (y) { a = 1; } } }
class A30 { void t() { if (!(x instanceof B a)) { return; } if (y) a = 1; } }
class A31 { void t() { if (!(x instanceof B a)) { return; } if (y) { } else { a = 1; } } }
class A32 { void t() { if (!(x instanceof B a)) { return; } if (y) { } else if (z) { a = 1; } } }
class A33 { void t() { if (!(x instanceof B a)) { return; } if (y) { { a = 1; } } } }
class A34 { void t() { if (!(x instanceof B a)) { return; } if ((a = 1) > 0) { } } }
class A35 { void t() { if (!(x instanceof B a)) { return; } (a = 1).b(); } }
class A36 { void t() { if (!(x instanceof B a)) { return; } a = 1; { } } }
class A37 { void t() { if (!(x instanceof B a)) { return; } { } a = 1; } }
class A38 { void t() { if (!(x instanceof B a)) { return; } a++; } }
class A39 { void t() { if (!(x instanceof B a)) { return; } while (y) { a++; } } }
class A40 { void t() { if (x instanceof B a) { { a = 1; } } } }
class A41 { void t() { if (x instanceof B a) { { { a = 1; } } } } }
class A42 { void t() { if (x instanceof B a) { if (y) { } else { a = 1; } } } }
class A43 { void t() { if (x instanceof B a) { if (y) { } else if (z) { } else { a = 1; } } } }
class A44 { void t() { if (x instanceof B a) { try { } finally { a = 1; } } } }
class A45 { void t() { if (x instanceof B a) { synchronized (y) { a = 1; } } } }
class A46 { void t() { if (x instanceof B a) { class L { void m() { a = 1; } } } } }
class A47 { void t() { if (x instanceof B a) { int c = a = 1; } } }
class A48 { void t() { if (x instanceof B a) while (y) a = 1; } }
class A49 { void t() { if (x instanceof B a) if (y) a = 1; } }
class A50 { void t() { if (x instanceof B a) if (y) { a = 1; } else a = 2; } }
class A51 { void t() { if (x instanceof B a) return a = 1; } }
class A52 { void t() { if (x instanceof B a) a++; } }
class A53 { void t() { if (x instanceof B a) ; else a = 1; } }
class A54 { void t() { if (y) { } else if (x instanceof B a) { a = 1; } } }
class A55 { void t() { if (y) { } else if (x instanceof B a) { a = 1; } else { } } }
class A56 { void t() { if (y) { } else if (x instanceof B a) { } else { a = 1; } } }
class A57 { void t() { if (y) { } else if (!(x instanceof B a)) { return; } a = 1; } }
class A58 { void t() { if (y) { } else { if (!(x instanceof B a)) { return; } a = 1; } } }
class A59 { void t() { if (y) { } else { if (!(x instanceof B a)) { return; } } a = 1; } }
class A60 { void t() { if (y) if (!(x instanceof B a)) { return; } a = 1; } }
class A61 { void t() { if (y) { if (!(x instanceof B a)) { return; } } a = 1; } }
class A62 { void t() { if (f(x instanceof B a)) { a = 1; } } }
class A63 { void t() { if (f(b -> x instanceof B a)) { a = 1; } } }
class A64 { void t() { if (y && (x instanceof B a || z)) { a = 1; } } }
class A65 { void t() { if ((x instanceof B a ? a = 1 : 2) > 0) { } } }
class A66 { void t() { if ((x instanceof B a ? 1 : 2) > 0) { a = 1; } } }
class A67 { void t() { if (x instanceof B a ? (a = 1) > 0 : y) { a = 2; } } }
class A68 { void t() { b = x instanceof B a ? 1 : a = 2; } }
class A69 { void t() { b = x instanceof B a && y ? a = 1 : 2; } }
class A70 { void t() { b = (x instanceof B a) ? (a = 1) : 2; a = 1; } }
class A71 { void t() { b = f(x instanceof B a) ? (a = 1) : 2; } }
class A72 { void t() { b = y ? x instanceof B a ? a = 1 : 2 : 3; } }
class A73 { void t() { b = y ? x instanceof B a : (a = 1); } }
class A74 { void t() { b = f(x instanceof B a ? a = 1 : 2); } }
class A75 { void t() { b = f(x instanceof B a ? f(a = 1) : 2); } }
class A76 { void t() { b = f(x instanceof B a ? a++ : 2); } }
class A77 { void t() { b = x instanceof B a ? y ? a = 1 : 2 : 3; } }
class A78 { void t() { return x instanceof B a ? a = 1 : 2; } }
class A79 { void t() { while (x instanceof B a ? (a = 1) > 0 : y) { } } }
class A80 { void t() { if (x instanceof B a) { a = 1; } else { a = 2; } } }
class A81 { void t() { if (x instanceof B a) { b.a = 1; } } }
class A82 { void t() { if (x instanceof B a) { a.a = 1; } } }
class A83 { void t() { if (x instanceof B a) { a <<= 1; a >>>= 1; a &= 1; a |= 1; a ^= 1; a -= 1; a *= 1; a /= 1; a %= 1; a >>= 1; } } }
class A85 { void t() { if (x instanceof B a) { b = a--; c = --a; } } }
class A86 { void t() { if (x instanceof B a) { b[a = 1] = 2; } } }
class A87 { void t() { if (x instanceof B a) { b[a = 1]++; } } }
class A88 { void t() { if (x instanceof B a) { b(a = 1).c = 2; } } }
class A89 { void t() { if (x instanceof B a) { b += a = 1; } } }
class A90 { void t() { if (x instanceof B a) { f(a[0] = 1, a.b = 2, a = 3); } } }
class A91 { void t() { if (x instanceof B a) { y = switch (z) { case 1 -> a = 1; default -> { yield a = 2; } }; } } }
class A92 { void t() { if (x instanceof B a) { (b) = a = 1; } } }
class A93 { void t() { if (x instanceof B a) { b.c = a = 1; } } }
class A94 { void t() { if (x instanceof B a) { b[0] = a = 1; } } }
class A95 { void t() { if (x instanceof B a && z instanceof C b) { a = 1; b = 1; } } }
class A96 { void t() { if (x instanceof B a && z instanceof C a) { a = 1; } } }
class A97 { void t() { if (x instanceof B a) { f(y instanceof C b ? b = 1 : 2); } } }
class A98 { void t() { if (x instanceof B a) { while (y instanceof C b) { a = 1; b = 1; } } } }
class A99 { void t() { if (x instanceof B a) { b = (a = 1); } } }
class A100 { void t() { if (x instanceof B a) { b = (C) (a = 1); } } }
class A101 { void t() { if (x instanceof B a) { b = -(a = 1); } } }
class A102 { void t() { if (x instanceof B a) { b = y && (a = c); } } }
class A103 { void t() { if (x instanceof B a) { a = 1 + (a = 2); } } }
class A104 { void t() { switch (y) { case 1: if (!(x instanceof B a)) { return; } a = 1; } } }
class A105 { void t() { switch (y) { case 1: if (!(x instanceof B a)) { return; } break; case 2: a = 1; } } }
class A106 { void t() { switch (y) { case C c: if (c instanceof B a) { a = 1; c = 2; } } } }
class A107 { void t() { switch (y) { case C c -> { if (c instanceof B a) { a = 1; } } } } }
class A108 { void t() { int z = x instanceof B a ? a = 1 : 2; } }
class A109 { void t() { int z = 1, w = x instanceof B a ? a = 1 : 2; } }
class A110 { void t() { if (x instanceof B a) { } else { } a = 1; } }
class A111 { void t() { if (x instanceof B a) { } else if (y) { } a = 1; } }

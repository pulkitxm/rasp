class A1 { void t() { for (int i = 0; i < 5; i++) { i = 1; } } }
class A2 { void t() { for (int i = 0; i < 5; i++) { i++; } } }
class A3 { void t() { for (int i = 0; i < 5; i++) { --i; } } }
class A4 { void t() { for (int i = 0; i < 5; i++) { i += 1; i -= 1; i *= 1; i /= 1; i %= 1; i >>= 1; i >>>= 1; i <<= 1; i &= 1; i |= 1; i ^= 1; } } }
class A5 { void t() { for (int i = 0; i < 5; i++) { (i)++; } } }
class A6 { void t() { for (int i = 0; i < 5; i++) { (i) = 1; } } }
class A8 { void t() { for (int i = 0; i < 5; i++) { a = i = 1; } } }
class A9 { void t() { for (int i = 0; i < 5; i++) { f(i++); } } }
class A10 { void t() { for (int i = 0; i < 5; i++) i++; } }
class A11 { void t() { for (int i = 0; i < 5; ) { i++; } } }
class A12 { void t() { for (int i = 0; ; i++) { i++; } } }
class A13 { void t() { for (int i = 0; ; ) { i++; } } }
class A14 { void t() { for (int i = 0; i < 5; j++) { i++; j++; } } }
class A15 { void t() { for (int i = 0, j = 0; i < 5; i++) { i++; j++; } } }
class A16 { void t() { for (int i = 0, j = 0; i < 5; i++, j++) { i++; j++; } } }
class A17 { void t() { for (int i = 0; i++ < 5; i++) { } } }
class A18 { void t() { for (int i = 0; i < 5; i++, i++) { } } }
class A19 { void t() { for (int i = 0; i < 5; i = i + 1) { i++; } } }
class A20 { void t() { for (int i = 0; i < 5; i += 1) { i++; } } }
class A21 { void t() { for (int i = 0; i < 5; f(i)) { i++; } } }
class A22 { void t() { for (int i = 0; i < 5; f(i++)) { i++; } } }
class A23 { void t() { for (int i = 0; i < 5; a = i++) { i++; a++; } } }
class A24 { void t() { for (int i = 0; i < 5; i.a++) { i++; } } }
class A25 { void t() { for (int i = 0; i < 5; (i)++) { i++; } } }
class A26 { void t() { int i; for (i = 0; i < 5; i++) { i++; } } }
class A27 { void t() { int i; for (; i < 5; i++) { i++; } } }
class A28 { void t() { for (int i = 0; i < 5; i++) { for (int j = 0; j < 5; j++) { i++; j++; } } } }
class A29 { void t() { for (int i = 0; i < 5; i++) { for (int j = 0; j < 5; i++) { i++; j++; } } } }
class A30 { void t() { for (int i = 0; i < 5; i++) { for (int i = 0; i < 5; i++) { i++; } i++; } } }
class A31 { void t() { for (int i = 0; i < 5; i++) { for (; ; i++) { } i++; } } }
class A32 { void t() { for (int i = 0; i < 5; i++) { new Z() { void m() { i++; } }; i++; } } }
class A33 { void t() { for (int i = 0; i < 5; i++) { new Z() { void m() { for (int j = 0; ; j++) { i++; j++; } } }; i++; } } }
class A34 { void t() { for (int i = 0; i < 5; i++) { new Z() { int a = i++; }; i++; } } }
class A35 { void t() { for (int i = 0; i < 5; i++) { f(x -> i++); } } }
class A36 { void t() { for (int i = 0; i < 5; i++) { f(x -> { i++; }); } } }
class A37 { void t() { for (int i = 0; i < 5; i++) { class L { void m() { i++; } } i++; } } }
class A38 { void t() { for (int i = 0; i < 5; i++) { interface L { default void m() { i++; } } i++; } } }
class A39 { void t() { for (int i = 0; i < 5; i++) { enum L { A39; void m() { i++; } } i++; } } }
class A40 { void t() { for (int i = 0; i < 5; i++) { record L(int b) { void m() { i++; } } i++; } } }
class A41 { void t() { for (int i = 0; i < 5; i++) { int i = 1; i = 2; } } }
class A42 { void t() { for (int i = 0; i < 5; i++) { while (x) { i++; } if (y) { i = 1; } else { i = 2; } } } }
class A43 { void t() { for (int i = 0; i < 5; i++) { this.i++; this.i = 1; } } }
class A44 { void t() { for (int i : a) { i++; i = 1; } } }
class A45 { void t() { for (int i : a) i++; } }
class A46 { void t() { for (final int i : a) { i++; } } }
class A47 { void t() { for (int i : a) { for (int j : b) { i++; j++; } j++; } } }
class A48 { void t() { for (int i : i++) { } } }
class A49 { void t() { for (int i : a) { for (int j = 0; ; j++) { i++; j++; } } } }
class A50 { void t() { for (int i = 0; ; i++) { for (int j : b) { i++; j++; } } } }
class A51 { void t() { for (int i : a) { new Z() { void m() { i++; } }; i++; } } }
class A52 { void t() { for (int i : a) { f(x -> { i++; }); } } }
class A53 { void t() { for (int i : a) { for (int i = 0; ; i++) { i++; } i++; } } }
class A54 { void t() { for (int i : a) { for (int i : b) { i++; } i++; } } }
class A55 { void t() { for (int i = 0; i < 5; i++) { } i++; } }
class A56 { void t() { for (int i = 0; i < 5; ++i) { i++; } } }
class A57 { void t() { for (int i = 0; i < 5; i <<= 1) { i++; } } }
class A58 { void t() { for (int i = 0; i < 5; i >>>= 1) { i++; } } }
class A59 { void t() { for (int i = 0; i < 5; x[i]++) { i++; x++; } } }
class A60 { void t() { for (int i = 0; i < 5; x[i] = i++) { i++; x++; } } }
class A61 { void t() { for (int i = 0; i < 5; i++) { x[i] = 1; x[i++] = 1; } } }
class A62 { void t() { for (int i = 0; i < (i = 5); i++) { } } }
class A63 { void t() { for (int i = (i = 1); i < 5; i++) { } } }
class A65 { void t() { for (int i = 0; i < 5; new Z() { void m() { i++; } }) { i++; } } }
class A66 { void t() { for (int i = 0; i < 5; f(x -> i++)) { i++; } } }
class A67 { void t() { for (a.i = 0; a.i < 5; a.i++) { a.i++; i++; a++; } } }
class A68 { void t() { for (i = 0, j = 0; i < 5; i++, j--) { i++; j++; } } }
class A69 { void t() { for (i++; i < 5; i++) { i++; } } }
class A70 { void t() { for (int i = 0; i < 5; i++) { switch (i++) { case 1: i++; } i++; } } }
class A71 { void t() { for (int i = 0; i < 5; i++) { try { i++; } catch (E i) { i = 1; } } } }
class A72 { void t() { for (int a[] = {0}; a[0] < 10; a[0]++) { a[0]++; } } }
class A73 { void t() { for (int i[] = {0}; ; i++) { i++; } } }
class A74 { void t() { for (Integer i = 0; ; i++) { i++; } } }
class A75 { void t() { for (List<A75> i = 0; ; i = 2) { i = 1; } } }
class A76 { void t() { for (var i = 0; ; i++) { i++; } } }
class A77 { void t() { for (Integer i : a) { i++; } } }
class A78 { void t() { for (List<A78> i : a) { i = 1; } } }
class A79 { void t() { for (String[] i : a) { i = 1; } } }
class A80 { void t() { for (var i : a) { i = 1; } } }
class A81 { void t() { for (int i = 0; ; i++) { for (int i = 0; i < 5; ) { i++; } } } }
class A82 { void t() { for (int i = 0; ; i++) { for (int i = 0; i < 5; ) { i++; } i++; } } }
class A83 { void t() { for (int i = 0; ; i++) { for (; i++ < 5; ) { } } } }
class A84 { void t() { for (int i = 0; ; i++) { for (i++; ; ) { } } } }
class A85 { void t() { for (int i = 0; ; i++) { for (int j = i++; ; ) { } } } }
class A86 { void t() { for (int i = 0; ; i++) { for (int j : i++) { } } } }
class A87 { void t() { for (int i = 0; ; i++) { int c = i++; int d = i = 1; } } }
class A88 { void t() { for (int i = 0; ; i++) { new Z() { int m() { for (int i = 0; ; i++) { i++; } i++; } }; i++; } } }
class A89 { void t() { for (int i = 0; ; i++, j = 1) { i++; j++; } } }
class A91 { void t() { for (int i = 0; ; i = i++) { i++; } } }
class A92 { void t() { for (int i = 0; ; j = i = 1) { i++; } } }
class A93 { void t() { for (int i = 0; ; --i) { i++; } } }
class A94 { void t() { for (int i = 0; ; i--) { i++; } } }
class A95 { void t() { for (int i = 0; ; i -= 1) { i++; } } }
class A96 { void t() { for (int i = 0; ; i++) { @X(i = 1) int j; } } }
class A97 { void t() { for (int i = 0; ; i++) { while (i++ < 5) { } do { } while (i++ < 5); } } }
class A98 { void t() { for (int i = 0; ; i++) { for (int j = 0; ; j++) { for (int k = 0; ; ) { i++; j++; k++; } i++; j++; } j++; } } }

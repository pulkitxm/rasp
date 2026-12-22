class F0 { X1<X2>.X3 a; }
class F1 { X1.X3<X2> a; }
class F2 { X1<X2>.X3<X4> a; }
class F3 { p.X1<X2>.X3 a; }
class F4 { p.X1.@X2 X3 a; }
class F5 { @X2 p.X1 a; }
class F6 { X1.@X2 X3<X4> a; }
class F7 { void f() { try { } catch (X1 | @X4 X2 a) { } } }
class F8 { void f() { try { } catch (p.X1 | @X4 X2 | X3 a) { } } }
class F9 { X1<X2>.X3<X4>.X5 a; }
class G0 { X1<X2>.X3.X4 a; }
class G1 { X1.X3.X4<X2> a; }
class G2 { X1<X2>.@X6 X3 a; }
class G3 extends X1<X2>.X3 { }
class G4 extends X1.X3<X4> implements p.X1.@X2 X3 { }
class G5 { G5.H a; }
class G6 { G6 a; class H { H a; } }
class G7 { Object a = X1<X2>.X3::new; Object b = new X4<X5>.X6<X7>(); }
class G8 { X1.@X2 X3 @X4 [] a; }
class G9 { @X1 @X2 X3 a; @X4() X5<@X6 X7> b; }

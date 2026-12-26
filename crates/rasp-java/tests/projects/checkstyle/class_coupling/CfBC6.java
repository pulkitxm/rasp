class F0 { a.b.@Q c.@Q D a; }
class F1 { X1.@Q X2.X3 a; }
class F2 { X1.@Q X2.@Q X3 a; }
class F3 { X1.X2.@Q X3.X4 a; }
class F4 { Object a = new X1.@Q X2(); }
class F5 { Object a = new p.X1.@Q X2(); }
class F6 { Object a = new X1<Q>.@Q X2(); }
class F7 extends X1.@Q X2 { }
class F8 { p.X1<Q>.X2<Q>.X3 a; }
class F9 { p.X1<Q>.@Q X2 a; }
class G0 { Object a = p.X1<Q>.X2::new; }
class G1 { Object a = X1<Q>.X2[]::new; }
class G2 { void f() throws X1.@Q X2 { } }
class G3 { p.X1.@Q X2<Q>.X3 a; }
class G4 { X1.@Q @Q X2 a; }

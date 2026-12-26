package x;

/** A. */
public class OuterTypes {
  int f0() { } K.B g0() { }
  int f1() { } K.B<X> g1;
  int f2() { } K.B<X>[] g2;
  int f3; K.B g3, g4;
  int f5; K . B g5;
  int f6; K<A.B> g6;
  int f7; private K.B g7;
  int f8; @A K.B g8;

  abstract K.B h0(); K.B h1(); <T> K.B h2(); abstract K.B h3();

  void a() {
    int a; K.B b = c();
    int d; final K.B e = c();
    try (K.B f = b(); R.C.D g = e()) { }
    try (K.B f = b(); R g = e()) { }
    try (K.B f = b(); final R.C g = e()) { }
    try (K.B f = b(); R.C<A> g = e();
       K.B h = b(); R.C<A>.D i = e()) { }
  }
}

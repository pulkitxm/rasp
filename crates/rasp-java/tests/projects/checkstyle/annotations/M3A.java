@X class
  A0 {
  @X int
    a;
  @X void
    b() { }
  @X <T>
    void c() { }
  @X <T
    > void d() { }
  @X List<
    String> e;
  @X a.
    b f;
  @X a
    .b g;
  @X int
    [] h;
  @X public int
    i;
  @X public
    @Y int j;
  @X A0
    () { }
  @X <T>
    A0(int a) { }
  void k(@X int
    a, @X
    int b, final @X
    int c, @X final
    int d) { }
  void l() { a = (@X
    B) c; a = (@X B
    ) c; a = (@X B)
    c; a = (@X @Y
    B) c; a = (@X
    @Y B) c; }
  void m() throws @X
    A { }
  void n() throws @X A,
    @Y B { }
  void o() throws A,
    @Y B { }
  void p() throws A, @Y
     B { }
  void o2() throws 
    @Y B { }
  Object q = new @X
    A();
  Object r = new 
    @X A();
  Object s = new @X A
    ();
  Object t = new @X
    int[2];
  Object u = new int @X
    [2];
  Object v = new <@X
    B>C();
  List<@X
    B> w;
  List<@X B, @Y
    C> x;
  List<? extends @X
    B> y;
  List<@X
    ? extends B> z;
  a.@X
    B a1;
  a.b.@X
    B a2;
  @X
    int a3() { }
  @X @Y int a4,
    a5;
  @X int a6, a7;
  @X
  int a8, a9;
}
class B implements @X
   C { }
class D implements @X C, @Y
   E { }
class F implements 
  @X C { }
@X interface
  G { @X int a = 1; }
@interface H { @X
  int a() default 1; @X int
  b(); @X int c()
  default 2; @X public
  int d(); @X @Y int e(); }
@X @interface
  I { }
@X @
  interface J { }
record K(@X int a) { @X public
  K { } @X
  K(int b) { } @X K
  { } }
@X record
  L() { }

@A class B1 { }
@A(1) class B2 { }
@A @B class B3 { }
@A
  @B
class B4 { }
@A
 class B5 { }
 @A
class B6 { }
  @A
class B7 {
  @A void a() { }
  @A(1) void b() { }
  @A() void c() { }
  @A({1}) void d() { }
  @A({}) void da() { }
  @A(x = 1) void e() { }
  @A(@B) void f() { }
  @A(@B(1)) void g() { }
  @A @B void h() { }
  @A @B(1) void i() { }
  @A(1) @B void j() { }
  @A
  @B void k() { }
  @A
  @B(1) void l() { }
  @A @B
  void m() { }
  @A(1) @B
  void n() { }
    @A
  void o() { }
  @A
    @B
  void p() { }
  @A public void q() { }
  public @A void r() { }
  public
  @A(1) void s() { }
  @A(1) public @B(2) void t() { }
  @A <T> void u() { }
  @A(1) <T> void v() { }
  @A(1)
  @B(1) @C
  @D(1) void w() { }
  @A(
    1) void x() { }
  @A(1) /* c */ void y() { }
  @A(1) // c
  void z() { }
  /** d */ @A(1)
  void aa() { }
  int k; @A(1)
  void ab() { }
  int l; @A
    @B(1)
  void ac() { }
  <T>
  void ad() { }
  @A(1)
      void ae() { }
  @A("a") void af() { }
  @A(X.class) void ag() { }
  @A(value = {1, 2}) void ah() { }
	@A(1)
	void ai() { }
	  @A(1)
	void aj() { }
  @A @A(1)
  @A(1) void ak() { }
}

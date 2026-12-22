class A {
  /** {@inheritDoc} */ void a() { }
  /** {@inheritDoc} */ @Override void b() { }
  /** {@inheritDoc} */ @java.lang.Override void c() { }
  /** {@inheritDoc} */ private void d() { }
  /** {@inheritDoc} */ static void e() { }
  /** {@inheritDoc} */ @Override private void f() { }
  /** {@inheritDoc} */ @Override static void g() { }
  /** {@inheritDoc} */ A() { }
  /** {@inheritDoc} */ int h;
  /** {@inheritDoc} */ class B { }
  /** @inheritDoc */ void i() { }
  /** x {@inheritDoc} y */ void j() { }
  /** {@inheritDoc
   */ void k() { }
  /** { @inheritDoc } */ void l() { }
  /** {@inheritDoc } */ void m() { }
  /**{@inheritDoc}*/ void n() { }
  /* {@inheritDoc} */ void o() { }
  // {@inheritDoc}
  void p() { }
  /** {@inheritDoc} */ public @Override void q() { }
  /** {@inheritDoc} */ @X void r() { }
  @X /** {@inheritDoc} */ void s() { }
  public /** {@inheritDoc} */ void t() { }
  /** {@inheritDoc} */ /** x */ void u() { }
  /** x */ /** {@inheritDoc} */ void v() { }
  /** {@inheritDoc} */ /* x */ void w() { }
  /** {@inheritDoc} */ // x
  void x() { }
  /** {@inheritdoc} */ void y() { }
  /** {@InheritDoc} */ void z() { }
  /** {@inheritDocs} */ void aa() { }
  /** {@inheritDoc x} */ void ab() { }
  /** {@inheritDoc}
   * @return x */ @X
  public int ac() { }
  /** @return {@inheritDoc} */ int ad() { }
  /** <pre>{@inheritDoc}</pre> */ int ae() { }
  /** {@code {@inheritDoc}} */ int af() { }
  /** {@inheritDoc} */ <T> void ag() { }
  /** {@inheritDoc} */ abstract void ah();
  int /** {@inheritDoc} */ ai() { }
  int aj(/** {@inheritDoc} */ int a) { }
  /** {@inheritDoc} */ @lang.Override void ak() { }
  /** {@inheritDoc} */ @Overrid void al() { }
  Object o = new Object() { /** {@inheritDoc} */ void am() { } };
  /** {@inheritDoc} */ private static void an() { }
  /** {@ inheritDoc} */ void ao() { }
  /**
   * {@inheritDoc}
   */
  void ap() { }
  /** {@inheritDoc} */

  void aq() { }
  /** {@link #x} {@inheritDoc} */ void ar() { }
  /** {@inheritDoc}{@inheritDoc} */ void as() { }
  /** <!-- {@inheritDoc} --> */ void at() { }
  /** {{@inheritDoc}} */ void au() { }
  /** \{@inheritDoc} */ void av() { }
  /** {@inheritDoc
   * } */ void aw() { }
  /** @see X {@inheritDoc} */ void ax() { }
  /** {@inheritDoc}**/ void ay() { }
  /**	{@inheritDoc}	*/ void az() { }
}
class B extends A { /** {@inheritDoc} */ void a() { } /** {@inheritDoc} */ private void b() { } Object o = new A() { /** {@inheritDoc} */ void c() { } }; class C { /** {@inheritDoc} */ void d() { } } }
class C implements A { /** {@inheritDoc} */ void a() { } }
interface D { /** {@inheritDoc} */ void a(); /** {@inheritDoc} */ static void b() { } /** {@inheritDoc} */ default void c() { } }
interface E extends D { /** {@inheritDoc} */ void a(); }
enum F { /** {@inheritDoc} */ X { /** {@inheritDoc} */ void a() { } }; /** {@inheritDoc} */ void b() { } }
enum G implements D { X { /** {@inheritDoc} */ void a() { } }; /** {@inheritDoc} */ void b() { } }
record H(int a) { /** {@inheritDoc} */ public int a() { } /** {@inheritDoc} */ H { } }
record I(int a) implements D { /** {@inheritDoc} */ public int b() { } }
@interface J { /** {@inheritDoc} */ int a(); }

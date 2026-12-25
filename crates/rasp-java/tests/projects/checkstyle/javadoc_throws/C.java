package a;
import java.io.IOException;
class B<T> {
  /** Doc. */
  void a() throws IOException { throw new java.io.IOException(); }
  /** Doc. */
  void b() throws java.io.IOException { throw new IOException(); }
  /** Doc. */
  void c() { if (a) { throw new x.A(); } throw new A(); }
  /** Doc. */
  void d() { if (a) { throw new A(); } throw new x.A(); }
  /** Doc. */
  void e() { if (a) { throw new y.A(); } throw new x.A(); }
  /** Doc. */
  @Override
  public void f() throws IOException { throw new Error(); }
  /** {@inheritDoc}
   * @throws Error a
   */
  public void g() throws IOException { throw new Error(); }
  /** Doc. {@inheritDoc} */
  public void h() throws IOException { throw new Error(); }
  /** {@inheritDoc} */
  static void i() throws IOException { throw new Error(); }
  /** Doc. */
  @Deprecated
  void j() throws IOException { }
  /** Doc. */
  void k() { Supplier s = () -> new Object() { int z() { return 1; } }; throw new Error(); }
  /** Doc. */
  void l() { try (var a = b()) { throw new Error(); } catch (Exception e) { } }
  /** Doc. */
  void m() { throw new A.B<String>(); }
  /** Doc. */
  /** Doc. */
  void o() { throw a.new B(); }
  /** Doc. */
  void p() { throw new A() { }; }
  /** Doc. */
  void q() { throw (A) new A(); }
  /** Doc. */
  /** Doc.
   * @throws A a */
  void s() throws A, B { }
  /** Doc.
   * @throws A, B a */
  void t() throws A, B { }
  /** Doc.
  void u() throws A { }
  /** Doc.
  void v() throws A { }
  /** Doc.
   * @throws A#b a */
  void w() throws A { }
  /** Doc. */
  /** Doc. */
  /** Doc. */
  void z() { try { throw new A(); } catch (A a) { throw new A(); } }
  /** Doc. */
  void aa() { try { } catch (A a) { try { throw new A(); } finally { } } }
  /** Doc. */
  void bb() { try { for (;;) { try { throw new A(); } catch (B b) { throw new B(); } } } catch (C c) { } }
  /** Doc. */
  void cc() { try (A a = z(() -> { throw new A(); })) { } }
  /** Doc. */
  void dd() { int a = switch (b) { default -> throw new A(); }; }
}

package a;
import java.io.IOException;
class A {
  /** Doc. */
  void a() throws IOException { }
  /** Doc.
   * @throws IOException x
   */
  void b() throws IOException { }
  /** Doc. */
  void c() { throw new IllegalStateException("x"); }
  /** Doc.
   * @throws IllegalStateException x
   */
  void d() { throw new IllegalStateException("x"); }
  /** Doc.
   * @throws IllegalArgumentException x
   */
  void e() { throw new IllegalStateException("x"); }
  /** Doc. */
  void f() { try { throw new IllegalStateException("x"); } catch (IllegalStateException e) { } }
  /** Doc. */
  void g() { RuntimeException r = new RuntimeException(); throw r; }
  /** Doc. */
  void h() { Runnable r = () -> { throw new IllegalStateException(); }; }
  /** Doc. */
  void i() { new Object() { void z() { throw new IllegalStateException(); } }; }
  /** Doc.
   * @throws IOException x
   */
  void j() { }
  /** Doc.
   * @exception java.io.IOException x
   */
  void k() throws IOException, java.util.concurrent.TimeoutException { }
  /** Doc. */
  void l() { throw new java.lang.IllegalStateException("x"); }
  /** Doc. */
  void m() { try { a(); } catch (IOException e) { throw new IllegalStateException(e); } }
  /** Doc. */
  void n() { try { throw new IllegalStateException("x"); } finally { } }
  /** Doc.
   * @throws RuntimeException x
   */
  void o() { throw new IllegalStateException("x"); }
  /** {@inheritDoc} */
  public void p() { throw new IllegalStateException("x"); }
  /** Doc.
   * @throws IOException x
   */
  void q() throws java.io.IOException { throw new IOException(); }
  /** Doc. */
  void r() { if (true) { throw new IllegalStateException(); } throw new IllegalStateException(); }
  /** Doc. */
  A() throws IOException { throw new Error(); }
}

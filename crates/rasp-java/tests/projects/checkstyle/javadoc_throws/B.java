package a;
import java.io.IOException;
class B<T> {
  /** Doc. */
  void a() { try { throw new IllegalStateException(); } catch (RuntimeException e) { } }
  /** Doc. */
  void b() { try { throw new IllegalStateException(); } catch (IllegalArgumentException e) { } }
  /** Doc. */
  void c() { try { throw new IllegalStateException(); } catch (IllegalArgumentException | IllegalStateException e) { } }
  /** Doc. */
  void d() { try { int a; } catch (Exception e) { throw new IllegalStateException(); } }
  /** Doc. */
  void e() { try { int a; } catch (Exception e) { int b; } finally { throw new IllegalStateException(); } }
  /** Doc. */
  void f() { try { try { throw new IllegalStateException(); } finally { } } catch (Exception e) { } }
  /** Doc. */
  void g() { throw (new IllegalStateException()); }
  /** Doc. */
  void h() { throw new Builder().make(); }
  /** Doc. */
  <E extends Exception> void i() throws E { }
  /** Doc.
   * @throws IOException a
   * @throws IOException b
   */
  void j() throws IOException { }
  /** Doc.
   * @throws Outer.Inner a
   */
  void k() throws Inner { }
  /** Doc.
   * @throws Inner a
   */
  void l() throws Outer.Inner { }
  /** Doc.
   * @throws x.Inner a
   */
  void m() throws Outer.Inner { }
  /** Doc. */
  void n() throws IOException, IOException { }
  /** Doc. */
  void o() { throw new Outer.Inner(); }
  /** Doc.
   * @throws Inner a
   */
  void p() { throw new Outer.Inner(); }
  /** Doc. */
  void q() throws IOException { throw new IOException(); }
  /** Doc. */
  void r() { try (var x = y()) { throw new IllegalStateException(); } }
  /** Doc. */
  void s() { throw a ? new IllegalStateException() : new Error(); }
  /** Doc. */
  void t() { throw new Gen<String>(); }
  /** Doc. */
  void u() { switch (a) { case 1 -> throw new IllegalStateException(); default -> { throw new Error(); } } }
  /** Doc. */
  void v() { class Z { void z() { throw new IllegalStateException(); } } }
  /** Doc. */
  void w() throws @A IOException { }
  /** Doc.
   * @throws IOException
   */
  void x() throws IOException { }
  /** Doc.
   * @throws
   */
  void y() throws IOException { }
  /** Doc. */
  void z() { try { a(); } catch (Exception e) { try { throw new IllegalStateException(); } catch (Exception f) { } } }
  /** Doc.
   * {@code x} @throws IOException a
   * @throws java.io.IOException b
   */
  void aa() throws IOException { throw new java.io.IOException(); }
  /** Doc. */
  int bb() throws IOException { return 1; }
  /** Doc. */
  void cc() { try { a(); } catch (Exception e) { throw new IllegalStateException(); } finally { throw new Error(); } }
  /** Doc. */
}
interface C { /** Doc. */ void a() throws IOException; }
record D(int a) { /** Doc. */ D { throw new IllegalStateException(); } }
@interface E { /** Doc. @return a */ int a(); }

/* head */
package a.b; // pkg

import java.util.List; /* i */
// before class
@Deprecated(since = "1") // ann
public class A<T extends B> /* g */ extends C { // open
  /** doc */
  private static final int x = 1, y = (2 + 3) * 4; // xy
  // before m
  @Override // o
  public <R> R m(final int a, T... b) throws D /* t */ {
    if (a > 1) { // then
      return null;
      // end of then
    } else if (a == 2) {
      foo(a, "s", 'c', 1.0f, 2L, a[1]); /* c1 */ /* c2 */
    } else { /* empty */ }
    // before for
    for (int i = 0; i < 3; i++) { continue; }
    switch (a) {
      // case one
      case 1: break; // brk
      default: // dflt
        x++;
    }
    Runnable r = () -> { /* l */ };
    String t = """
        text // no
        """; // tb
    /* last */
  }
  /* between */
  enum E { P, Q { /* q */ }, /* z */ R; }
  // at end
}
// eof

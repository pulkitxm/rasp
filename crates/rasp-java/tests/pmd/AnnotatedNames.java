package a;

class AnnotatedNames {
  private final int d @Deprecated [] = null;
  private int e @a.B(c = "x") [] @F [];
  private int f @a.B(c = X) [], g @a.B(c = (1 + 2)) [];
  private @F int h, i @F [], j;
  private @F String @F [] k @F [], l;
  private a.@F List<@F String> m, n[];

  void x(AnnotatedNames this, int g @C []) {}

  class Inner {
    void y(AnnotatedNames.Inner this, int Bad @D [], int @D ... Worse) {}

    Inner(AnnotatedNames AnnotatedNames.this) {}
  }

  void z() {
    var V = 1;
    var _ = 1;
    F f = (A, B) -> 1;
    F g = (var A, final @F var B) -> 1;
    F h = A -> 1;
    int Q @F [] = {1}, R;
    for (@F String S : t) {}
    try (Res Tt = u(); Tt) {} catch (final A | B Ee) {}
    if (o instanceof String P && p instanceof R(var Y, int Z)) {}
  }
}

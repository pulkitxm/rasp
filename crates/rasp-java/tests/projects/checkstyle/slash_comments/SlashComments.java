package f; class SlashComments {
    /// x
    /// y
  int cc;
  /// a
    /// b
  int aa;

  void a(int b) {
    switch (b) {
      case 1:
        a(1);
        /// fall through
        /// foo
      case 2:
        a(2);
        /// foo
        /// fall through
      case 3:
        a(3);
        ///e
      default:
        break;
    }
  }

  <T extends A<B>  & C> void one() {
  }

  <T extends A<B> & C> void two() {
  }

  <T extends A<B>& C> void three() {
  }

  /** 𝒳 <p>x. */
  int wide = 1; /** 𝒳 <p>x. */ int wider = 1;

  /* 𝒳 */ /** 𝒳.
            * b.
            */ int widest = 1;

  int a_a;

  @SuppressWarnings("MemberName") int b_b;
  // CHECKSTYLE.OFF: MemberName
  int c_c;
  // CHECKSTYLE.ON: MemberName
  int d_d;
}

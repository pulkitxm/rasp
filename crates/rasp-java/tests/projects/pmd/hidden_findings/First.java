class First {
  class Inside {}
  interface Within {}
  static final String NAME = "PMD.UnusedLocalVariable";
  @SuppressWarnings("PMD.UnusedPrivateField") private int hidden;
  private int marked; // NOPMD
  private int plain;
  void bb(int a) {}
  void cc(int b) {}
  @SuppressWarnings(NAME) void dd() { int unused = 1; }
  @SuppressWarnings(First.NAME) void ee() { int unused = 1; }
  void ff() { int unused = 1; }
  <@SuppressWarnings("PMD") Tt> void generic(Tt param) {}
  <Uu> void other(Uu param) {}
}
class Other {
  void gg(int c) {}
}

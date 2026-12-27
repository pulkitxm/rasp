class A {
  boolean sealed;
  int permits, record, non, when, yield;
  void a() {
    if (sealed) { sealed = false; }
    int sealed = 1;
    g(sealed + permits + record + non + when);
    this.sealed.x();
    sealed.x();
    sealed();
  }
  void sealed() { }
  void h(boolean sealed) { }
}

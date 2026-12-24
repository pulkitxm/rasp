class A {
  int a = 1, b;
  void f() {
    if ("a" == b) { return 1; }
    if (this == null) { return; }
    if (this == this || null != null) { return; }
    switch (a) { case 1: switch (b) { default: } default: }
    switch (a) { case 1: switch (b) { default: } case 2: switch (c) { case 1: } }
    for (;;) { for (;;) { } }
    for (int i = 0, j = 0; ; i++, j++) { return; }
    try { return; } catch (E e) { return; } finally { return; }
    assert a = 1;
    x("a" + "b" + c, "d");
    int a, b;
    ;
  }
  void g() { x(this); { return; } }
  int h; class B { int i; void j() { } }
}

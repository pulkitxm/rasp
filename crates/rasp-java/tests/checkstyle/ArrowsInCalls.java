package a;

class ArrowsInCalls {
  void x() {
    a = f(switch (b) { case 1 -> 1; default -> 1; });
    a = f(switch (b) { case 1 -> 1; default -> 1; }) - 1;
    a = f(switch (b) { case 1 -> 1; default -> 1; }) - g();
    a = f(switch (b) { case 1 -> 1; default -> g(); });
    a = f(switch (b) { case 1 -> g(); default -> g(); });
    a = f(switch (b) { case 1 -> 1; default -> { c = 1; yield 1; } });
    a = f(switch (b) { case 1 -> { c(); yield 1; } default -> { c = 1; yield 1; } });
    a = f(switch (b) { case 1: yield 1; default: yield 1; });
    a = f(switch (b) { case 1 -> 1; default -> 1; }, g());
    a = f(switch (b) { case 1 -> 1; default -> 1; }, e -> 1);
    a = f(switch (b) { case 1 -> 1; default -> 1; }, e -> { b(); });
    a = f(e -> { b(); }, switch (b) { case 1 -> 1; default -> 1; });
    a = f(switch (b) { case 1 -> 1; default -> f(e -> { b(); }); });
    a = f(switch (b) { case 1 -> 1; default -> 1; }).g();
    f(switch (b) { case 1 -> 1; default -> 1; }).a = g();
    a = f(switch (b) { case 1 -> 1; default -> 1; }); a = 2;
    a = 1; a = f(switch (b) { case 1 -> 1; default -> 1; });
    f(switch (b) { case 1 -> 1; default -> 1; });
    int a = f(switch (b) { case 1 -> 1; default -> 1; }), c = 1;
    return f(switch (b) { case 1 -> 1; default -> 1; });
    if (f(switch (b) { case 1 -> 1; default -> 1; })) { int c; }
    if (f(switch (b) { case 1 -> 1; default -> 1; })) { c = 1; }
    if (f(switch (b) { case 1 -> 1; default -> 1; })) { c(); }
    a = f(new B[] { switch (b) { case 1 -> 1; default -> 1; } });
    a = new B(switch (b) { case 1 -> 1; default -> 1; });
    a = new B(switch (b) { case 1 -> 1; default -> 1; }) { int c; };
    a = new B(switch (b) { case 1 -> 1; default -> 1; }) { };
    a = f(new B(switch (b) { case 1 -> 1; default -> 1; }) { });
    a = f(() -> { switch (b) { case 1: a(); } });
    a = f(() -> { switch (b) { case 1 -> c(); default -> c(); } });
    a = f(() -> switch (b) { case 1 -> 1; default -> 1; });
    a = (switch (b) { case 1 -> 1; default -> 1; });
    a = (switch (b) { case 1 -> 1; default -> 1; }) - g();
    a = switch (b) { case 1 -> 1; default -> 1; } - g();
    a = switch (b) { case 1 -> 1; default -> 1; };
    a = switch (b) { case 1: yield 1; default: yield 1; };
  }
}

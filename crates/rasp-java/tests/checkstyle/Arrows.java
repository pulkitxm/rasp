package a;

class Arrows {
  void x() {
    a(); switch (b) { case 1 -> c(); default -> d(); }
    a(); switch (b) { case 1 -> c = 1; default -> d(); }
    a = 1; switch (b) { case 1 -> c = 1; default -> d(); }
    a = 1; switch (b) { case 1: c = 1; default: d(); }
    switch (b) { case 1 -> { c = 1; } default -> d(); }
    switch (b) { case 1 -> { c = 1; } default -> { d = 1; } }
    switch (b) { case 1 -> c = 1; default -> { d = 1; } }
    switch (b) { case 1 -> { } default -> { d = 1; } }
    switch (b) { case 1 -> throw c; default -> { d = 1; } }
    a = switch (b) { case 1 -> 1; default -> { yield 1; } };
    a = switch (b) { case 1 -> { yield 1; } default -> 1; };
    a = switch (b) { case 1 -> f(e -> { b(); }); default -> 1; };
    a = switch (b) { case 1 -> f(e -> { b(); }); default -> f(e -> 1); }; a = 1;
    a = f(switch (b) { case 1 -> 1; default -> 1; });
    a = f(switch (b) { case 1 -> 1; default -> 1; }); a = 2;
    a = f(e -> switch (b) { case 1 -> 1; default -> 1; }); a = 2;
    f(e -> { a = switch (b) { case 1 -> 1; default -> { c = 1; yield 1; } }; });
    f(e -> { a = switch (b) { case 1 -> f(d -> { d(); }); default -> 1; }; });
    if (f(e -> { b(); })) switch (b) { case 1 -> { c = 1; } default -> { } }
    if (f(e -> { b(); })) { switch (b) { case 1 -> { } default -> { } } c = 1; }
    if (f(e -> { b(); })) { switch (b) { default -> { c = 1; int d; } } }
    if (f(e -> { b(); })) { switch (b) { case 1: default: c = 1; int d; } }
  }
}

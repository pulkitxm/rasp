class A { void f() {
  switch (a) { case B b -> { if (c) { } } }
  switch (a) { case B b -> { if (c) { } else { } } }
  switch (a) { case B b -> { if (c) x(); } }
  switch (a) { case B b -> { x(); if (c) { } } }
  switch (a) { case B b -> { if (c) { } x(); } }
  switch (a) { case B b: if (c) { } }
  switch (a) { case B b: if (c) { } break; }
  switch (a) { case B b: { if (c) { } } }
  switch (a) { case B b: { if (c) { } } break; }
  switch (a) { case B b: { if (c) { } break; } }
  switch (a) { case B b when d -> { if (c) { } } }
  switch (a) { case 1 -> { if (c) { } } }
  switch (a) { case 1: if (c) { } }
  switch (a) { case B(int b) -> { if (c) { } } }
  switch (a) { case B(C(var d)) -> { if (c) { } } }
  switch (a) { default -> { if (c) { } } }
  switch (a) { case null -> { if (c) { } } }
  switch (a) { case null, default -> { if (c) { } } }
  switch (a) { case B b -> { { if (c) { } } } }
  switch (a) { case B b -> { ; if (c) { } } }
  switch (a) { case B b -> { if (c) { } ; } }
  switch (a) { case B b -> { while (c) { } } }
  switch (a) { case B b -> { if (c) { } else if (d) { } } }
  switch (a) { case B b -> { if (c) { if (d) { } } } }
  switch (a) { case B b -> { /* x */ if (c) { } // y
  } }
  int x = switch (a) { case B b -> { if (c) { yield 1; } } };
  int x = switch (a) { case B b -> { if (c) { yield 1; } yield 2; } };
  int x = switch (a) { case B b: if (c) { yield 1; } };
  switch (a) { case B b: case C d: if (c) { } }
  switch (a) { case B b, C d -> { if (c) { } } }
  switch (a) { case B _ -> { if (c) { } } }
  switch (a) { case B b: if (c) { } case C d: if (c) { } default: if (c) { } }
  switch (a) { case B b -> { if (c) { } } case C d -> { if (c) { } } default -> { if (c) { } } }
  switch (a) { case X, Y -> { if (c) { } } }
  switch (a) { case "a" -> { if (c) { } } }
  switch (a) { case X.Y -> { if (c) { } } }
  switch (a) { case B b -> { l: if (c) { } } }
  switch (a) { case B b: ; if (c) { } }
  switch (a) { case final B b -> { if (c) { } } }
  switch (a) { case B b -> throw c; }
  switch (a) { case B b: if (c) { } else { } }
  switch (a) { case 1: case B b: if (c) { } }
  switch (a) { case B b -> { if (c) { } return; } }
  switch (a) { case B b -> { if (c) { } break; } }
  switch (a) { case B b: if (c) { } ; }
} }

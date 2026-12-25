class A { void f() {
  switch (a) { case B b -> { break; } }
  switch (a) { case B b -> { ; ; if (c) { } ; ; } }
  switch (a) { case B b -> { if (c) { } break l; } }
  switch (a) { case B b -> { if (c) { } if (d) { } } }
  switch (a) { case B b -> { if (c) { } ; break; } }
  switch (a) { case B b -> { if (c) { } break; ; } }
  switch (a) { case B b -> { break; if (c) { } } }
  switch (a) { case B b -> { ; if (c) { } break; } }
  switch (a) { case B b -> { if (c) { } break; break; } }
  switch (a) { case B b -> { if (c) { } yield 1; } }
  switch (a) { case B b -> { if (c) { } continue; } }
  switch (a) { case B b -> { if (c) { } else { } break; } }
  switch (a) { case B b -> { int d; } }
  switch (a) { case B b -> { if (c) { } class D { } } }
  switch (a) { case B b -> { } }
  switch (a) { case B b -> x(); }
  switch (a) { case B b -> { x(); break; } }
  switch (a) { case B b -> { if (c) { } int d = 1; } }
  switch (a) { case B b -> { if (c) { } d = 1; } }
  switch (a) { case B b -> { if (c) { } throw c; } }
  switch (a) { case B b -> { if (c) { } { } } }
} }

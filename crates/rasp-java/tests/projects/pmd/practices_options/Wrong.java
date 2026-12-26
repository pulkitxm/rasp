package a.b;
import java.util.*;
import java.io.*;
import static java.util.Collections.*;
import static org.junit.Assert.*;
import static org.junit.jupiter.api.Assertions.*;
import static org.junitx.Foo.*;
import java.util.List;
class Right { }
@interface Ann { int a(); }
enum En { A, B, C, D; }
sealed interface Shape permits Sq, Ci, Tr {}
record Sq(int a) implements Shape {} record Ci() implements Shape {} final class Tr implements Shape {}
sealed interface Inf { record X() implements Inf {} record Y() implements Inf {} sealed interface Z extends Inf { record Z1() implements Z {} record Z2() implements Z {} } }
sealed abstract class Sc { static final class S1 extends Sc {} static final class S2 extends Sc {} }
class Switches {
  int f(En e, Shape s, Inf i, Sc c, int n, String t, boolean b) {
    final int q;
    switch (e) { case A: q = 1; break; case B: q = 2; break; case C: q = 3; break; case D: q = 4; break; default: q = 5; }
    final int q2;
    switch (e) { case A: q2 = 1; break; case B: q2 = 2; break; case C: q2 = 3; break; case D: q2 = 4; break; default: throw new Error(); }
    final int q3;
    switch (e) { case A -> q3 = 1; case B -> q3 = 2; case C -> q3 = 3; case D -> q3 = 4; default -> throw new Error(); }
    final int q4;
    switch (e) { case A -> q4 = 1; case B -> q4 = 2; case C -> q4 = 3; case D -> q4 = 4; default -> { throw new Error(); } }
    final int q5;
    switch (e) { case A -> q5 = 1; case B, C, D -> q5 = 2; default -> { f(null, s, i, c, n, t, b); throw new Error(); } }
    switch (e) { case A, B, C, D: break; default: break; }
    switch (e) { case A, B, C: break; default: break; }
    int r = switch (e) { case A -> 1; default -> 2; };
    r = switch (e) { case A, B, C, D -> 1; default -> 2; };
    r = switch (e) { default -> 2; };
    r = switch (e) { case null, default -> 2; };
    r = switch (e) { case null -> 1; case A, B, C -> 3; default -> 2; };
    r = switch (e) { case A, B -> 1; default -> 2; };
    r = switch (s) { case Sq z -> 1; case Ci z -> 2; case Tr z -> 3; default -> 4; };
    r = switch (s) { case Sq z -> 1; case Ci() -> 2; case Tr z -> 3; default -> 4; };
    r = switch (s) { case Sq z -> 1; case Ci z -> 2; default -> 4; };
    r = switch (s) { default -> 4; };
    r = switch (s) { case Sq z when z.a() > 1 -> 1; case Ci z -> 2; case Tr z -> 3; default -> 4; };
    switch (s) { case Sq z -> {} case Ci z -> {} case Tr z -> {} default -> {} }
    r = switch (i) { case Inf.X x -> 1; case Inf.Y y -> 2; case Inf.Z z -> 3; default -> 4; };
    r = switch (i) { case Inf.X x -> 1; case Inf.Y y -> 2; case Inf.Z.Z1 z -> 3; case Inf.Z.Z2 z -> 3; default -> 4; };
    r = switch (i) { case Inf.X x -> 1; default -> 4; };
    r = switch (c) { case Sc.S1 x -> 1; case Sc.S2 y -> 2; default -> 4; };
    r = switch (c) { case Sc.S1 x -> 1; default -> 4; };
    r = switch (n) { case 1 -> 1; default -> 4; };
    r = switch (t) { case "a" -> 1; default -> 4; };
    r = switch (Thread.currentThread().getState()) { case NEW, RUNNABLE -> 1; default -> 4; };
    switch (Thread.currentThread().getState()) { case NEW: case RUNNABLE: case BLOCKED: case WAITING: case TIMED_WAITING: case TERMINATED: break; default: }
    r = switch ((e)) { case A -> 1; default -> { yield 2; } };
    r = switch (java.util.concurrent.TimeUnit.DAYS) { case DAYS -> 1; default -> throw new Error(); };
    Runnable g = () -> { final int w; switch (e) { case A, B, C, D -> w = 1; default -> w = 2; } };
    return r;
  }
  final int field;
  Switches(En e) { switch (e) { case A: this.field = 1; break; case B, C, D: this.field = 2; break; default: field = 3; } }
}

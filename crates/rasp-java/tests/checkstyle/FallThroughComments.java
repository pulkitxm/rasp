package a;

class F2 {
  int f(int a) {
    switch (a) { case 1: while (a > 1) { a++; }
 case 2: } // 0
    switch (a) { case 1: for (;;) { a++; }
 case 2: } // 1
    switch (a) { case 1: do { a++; } while (true);
 case 2: } // 2
    switch (a) { case 1: while (true) { if (a > 1) break; }
 case 2: } // 3
    switch (a) { case 1: while (true) { if (a > 1) { break; } a++; }
 case 2: } // 4
    switch (a) { case 1: while (true) { while (a > 1) { break; } }
 case 2: } // 5
    switch (a) { case 1: while (true) { switch (a) { case 1: break; } }
 case 2: } // 6
    switch (a) { case 1: for (int i = 0; ; i++) { a++; }
 case 2: } // 7
    switch (a) { case 1: for (int i = 0; i < 1; i++) { a++; }
 case 2: } // 8
    switch (a) { case 1: for (int i : x) { return 1; }
 case 2: } // 9
    switch (a) { case 1: for (int i : x) { a++; }
 case 2: } // 10
    switch (a) { case 1: while (true) a++;
 case 2: } // 11
    switch (a) { case 1: while (true);
 case 2: } // 12
    switch (a) { case 1: for (;;);
 case 2: } // 13
    switch (a) { case 1: while (true) { continue; }
 case 2: } // 14
    switch (a) { case 1: while (a > 1) { continue; }
 case 2: } // 15
    switch (a) { case 1: while (!false) { a++; }
 case 2: } // 16
    switch (a) { case 1: while ((true)) { a++; }
 case 2: } // 17
    switch (a) { case 1: do { break; } while (true);
 case 2: } // 18
    switch (a) { case 1: do { a++; } while (a > 1);
 case 2: } // 19
    switch (a) { case 1: do { return 1; } while (a > 1);
 case 2: } // 20
    switch (a) { case 1: switch (a) { case 1: a++; default: return 1; }
 case 2: } // 21
    switch (a) { case 1: switch (a) { case 1: break; default: return 1; }
 case 2: } // 22
    switch (a) { case 1: switch (a) { case 1: if (a > 1) break; default: return 1; }
 case 2: } // 23
    switch (a) { case 1: switch (a) { case 1: return 1; default: a++; }
 case 2: } // 24
    switch (a) { case 1: switch (a) { }
 case 2: } // 25
    switch (a) { case 1: switch (a) { case 1 -> { return 1; } default -> { return 2; } }
 case 2: } // 26
    switch (a) { case 1: switch (a) { case 1 -> throw x; default -> throw y; }
 case 2: } // 27
    switch (a) { case 1: switch (a) { case 1 -> a(); default -> { return 2; } }
 case 2: } // 28
    switch (a) { case 1: switch (a) { case 1 -> { return 1; } }
 case 2: } // 29
    switch (a) { case 1: switch (a) { default -> throw y; }
 case 2: } // 30
    switch (a) { case 1: try { return 1; } finally { }
 case 2: } // 31
    switch (a) { case 1: try { a++; } catch (E e) { return 1; } finally { a++; }
 case 2: } // 32
    switch (a) { case 1: try { return 1; } catch (E e) { return 1; } finally { a++; }
 case 2: } // 33
    switch (a) { case 1: try (A b = c()) { return 1; }
 case 2: } // 34
    switch (a) { case 1: try { break; } catch (E e) { throw e; }
 case 2: } // 35
    switch (a) { case 1: return 1; ;
 case 2: } // 36
    switch (a) { case 1: { } 
 case 2: } // 37
    switch (a) { case 1: { { return 1; } }
 case 2: } // 38
    switch (a) { case 1: { return 1; } { }
 case 2: } // 39
    switch (a) { case 1: if (a > 1) { return 1; } else if (a > 2) { return 2; } else { return 3; }
 case 2: } // 40
    switch (a) { case 1: if (a > 1) { return 1; } else if (a > 2) { return 2; }
 case 2: } // 41
    switch (a) { case 1: if (true) { return 1; }
 case 2: } // 42
    switch (a) { case 1: if (a > 1) break; else continue;
 case 2: } // 43
    switch (a) { case 1: x: { a++; break x; }
 case 2: } // 44
    switch (a) { case 1: x: for (;;) { continue x; }
 case 2: } // 45
    switch (a) { case 1: class Z {}
 case 2: } // 46
    switch (a) { case 1: a++; // fall through /* x */
 case 2: } // 47
    switch (a) { case 1: a++; // Fall through
 case 2: } // 48
    switch (a) { case 1: a++; // Falls through
 case 2: } // 49
    switch (a) { case 1: a++; // falls thru x
 case 2: } // 50
    switch (a) { case 1: a++; // fall_through
 case 2: } // 51
    switch (a) { case 1: a++; // fallsThrough
 case 2: } // 52
    switch (a) { case 1: a++; // fall-thru
 case 2: } // 53
    switch (a) { case 1: a++; // falls-thru
 case 2: } // 54
    switch (a) { case 1: a++; /* a */ // fall through
 case 2: } // 55
    switch (a) { case 1: a++; // fall through
 // fall through 2
 case 2: } // 56
    switch (a) { case 1: a++; // fall through
 /* x */
 case 2: } // 57
    switch (a) { case 1: a++;

 // fall through


 case 2: } // 58
    switch (a) { case 1: a++; /* fall through */ /* x */
 case 2: } // 59
    switch (a) { case 1: { a++; } // fall through
 case 2: } // 60
    switch (a) { case 1: { a++; /* fall through */ }
 case 2: } // 61
    switch (a) { case 1: { a++; // fall through
 }
 case 2: } // 62
    switch (a) { case 1: { a++;
 // fall through
 } // x
 case 2: } // 63
    switch (a) { case 1: if (a > 1) { a++; // fall through
 }
 case 2: } // 64
    switch (a) { case 1: a++; // fall through -
 case 2: } // 65
    switch (a) { case 1: a++; // falls through to the next
 case 2: } // 66
    switch (a) { case 1: a++; // nofall through
 case 2: } // 67
    switch (a) { case 1: a++;
 /* a
 fall through */
 case 2: } // 68
    switch (a) { case 1: a++;
 /*
 fall through
 */
 case 2: } // 69
    switch (a) { case 1: synchronized (a) { a++; }
 case 2: } // 70
    switch (a) { case 1: throw x;
 case 2: } // 71
    switch (a) { case 1: yield 1;
 case 2: } // 72
  }
}

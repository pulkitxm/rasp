package a;

class Fall {
  int f(int a) {
    switch (a) {
      case 1: a++;
      case 2: { a++; }
      case 3: { return 1; }
      case 4: { a++; } return 1;
      case 5: if (a > 1) { return 1; } else { return 2; }
      case 6: if (a > 1) { return 1; }
      case 7: if (a > 1) return 1; else a++;
      case 8: while (true) { a++; }
      case 9: while (true) { return 1; }
      case 10: for (;;) { return 1; }
      case 11: do { return 1; } while (true);
      case 12: try { return 1; } finally { a++; }
      case 13: try { return 1; } catch (Exception e) { return 2; }
      case 14: try { return 1; } catch (Exception e) { a++; }
      case 15: try { a++; } finally { return 1; }
      case 16: synchronized (this) { return 1; }
      case 17: throw new Error();
      case 18: switch (a) { case 1: return 1; default: return 2; }
      case 19: switch (a) { case 1: return 1; }
      case 20: switch (a) { default: break; }
      case 21: a++; // fall through
      case 22: a++; // fallthrough
      case 23: a++; // falls through
      case 24: a++; // fall-through
      case 25: a++; // FALL THROUGH
      case 26: a++; // FALLTHRU
      case 27: a++; // fallthru because
      case 28: a++; // $FALL-THROUGH$
      case 29: a++; /* fall through */
      case 30: a++; /* fall through */ case 31: a++;
        // $FALL-THROUGH$

      case 32: a++;
        // fall through
        // more
      case 33: a++;
        /* falls
         * through */
      case 34: a++;
        // it does fall through here
      case 35: a++;
        // Fall Through
      case 36:
        // fall through
        a++;
      case 37: a++; // no break
      case 38: a++; // intentional fallthrough
      case 39: { a++; // fall through
        }
      case 40: { a++;
        // fall through
        }
      case 41: continue;
      case 42: x: { break x; }
      case 43: x: while (true) { break x; }
      case 44: ;
      case 45: {}
      case 46: a: return 1;
      case 47: System.exit(1);
      case 48: a++; // fallsthrough
      case 49: a++; // fall thru
      case 50: a++; // falls-through.
      case 51: a++; // fallthrough, really
      case 52: a++;
        /** fall through */
      case 53: a++; // Falls   through
      case 54: while (true) { break; }
      case 55: while (a > 1) { return 1; }
      default: a++;
    }
    switch (a) { case 1: a++; }
    switch (a) { case 1 -> a++; case 2 -> { a++; } }
    return switch (a) { case 1: yield 2; case 2: a++; default: yield 3; };
  }
}

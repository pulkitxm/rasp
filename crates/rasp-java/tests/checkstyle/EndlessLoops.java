package x;

/** A. */
public class EndlessLoops {
  void all(int a, boolean b) {
    switch (a) {
      case 1:
        while (true) {
          if (b) {
            continue;
          } else {
            break;
          }
        }
      case 2:
        while (true) {
          if (b) {
            run();
          }
        }
      case 3:
        inner:
        while (true) {
          break inner;
        }
      case 4:
        while (b) {
          break;
        }
      case 5:
        switch (a) {
          case 1:
            return;
          default:
        }
      case 6:
        for (; ; ) {
          run();
        }
      default:
        run();
    }
  }
}

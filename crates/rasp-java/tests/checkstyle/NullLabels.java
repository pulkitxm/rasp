package x;

/** A. */
public class NullLabels {
  void all(String a) {
    switch (a) {
      case null:
        run();
        break;
      case "b":
        run();
    }
    switch (a) {
      case "b":
        run();
        break;
      case null:
        run();
    }
    switch (a) {
      case "b":
        run();
    }
  }
}

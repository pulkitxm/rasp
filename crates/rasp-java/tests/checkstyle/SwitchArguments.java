package cases;

/** Switches in calls. */
public class SwitchArguments {
  void arguments(int a) {
    first(b ->
            switch (b) {
              case 1 -> 2;
              default -> 3;
            })
        .second();
    first(
            switch (a) {
              case 1 -> 2;
              default -> 3;
          })
        .second();
    first(b -> switch (b) {
      case 1 -> 2;
      default -> 3;
    }).second();
  }

  void receivers(int a) {
    int c = (switch (a) {
      case 1 -> "2";
      default -> "3";
    }).length();
    int d = (switch (a) {
      case 1 -> "2";
      default -> "3";
        }).length();
    int e = (switch (a) {
      case 1 -> "2";
      default -> "3";
    })
        .length();
    int f =
        (switch (a) {
          case 1 -> "2";
          default -> "3";
        }).length();
  }
}

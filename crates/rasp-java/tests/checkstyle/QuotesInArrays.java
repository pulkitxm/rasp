package x;

/** A. */
public class QuotesInArrays {
  String[] all() {
    String[] some = {
      """
      a
      """
          + b(),
      "c"
          + """
          d
          """,
      """
      e
        """
    };
    return some;
  }

  String one() {
    return
        c()
        +
    """
    a
    """;
  }

  void two() {
    new One(
    """
    a
    """);
  }
}

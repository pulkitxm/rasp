record Records(int first, int _second, String[] names) {
  static int Shared;
  public int first() { return first; }
  @Override public int _second() { return _second; }
  String[] names() { return names [0].isEmpty() ? null : names; }
  int[ ] sizes() { return new int [] {1, 2}; }
  String text() {
    return """
      text
        """;
  }
  class Fields { int f; int foo_1; int foo1_2; final int Upper = 1; static int Free; }
}

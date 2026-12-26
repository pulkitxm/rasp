class Returns {
  Object x(int a) { if (a == 1) { return a; } return () -> { stop(); }; }
  void y() { return; }
  Object z() { return switch (a) { default -> 1; }; } /// b
  /// c
  int d; ///e
  ///f
}

package a;

class Errors {
  class Own extends Error {}

  class Full extends java.lang.Error {}

  class Machine extends OutOfMemoryError {}

  class Thrown extends Throwable {}

  class ThrownFull extends java.lang.Throwable {}

  class Fine extends Exception {}

  Object make() {
    return new Error() {};
  }
}

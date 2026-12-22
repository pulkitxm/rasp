package a;

class Extended extends Base {
  static class Base {
    private Base() {}
  }

  static class Other {
    private Other() {}
  }

  static class Sub extends Other {}

  static class Generic<T> {
    private Generic() {}
  }

  static class GenericSub extends Generic<String> {}

  static class Anon {
    private Anon() {}

    static Anon make() {
      return new Anon() {};
    }
  }

  static class Far {
    private Far() {}
  }

  class Lost extends Unknown.Far {}

  static class Named {
    private Named() {}
  }

  class Dotted extends Extended.Named {}
}

class Outside extends Other {}

// @dart=3.12
class Holder {
  Holder(final int a, {final int? b, final this.c}) {
    print([a, b]);
  }
  final int? c;
  void method(final int a, int b, [final c]) {}
}

void function(final int a, void Function(int) b) {}

final Function closure = (final a, b) => 1;

class NoBody {}

class OldName {
  OldName();
  factory OldName.make() => OldName();
}

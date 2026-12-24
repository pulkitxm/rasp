import 'dart:core';

class Point {
  final int x;
  Point.origin() : x = 0;
  Point(this.x);
  Point.of(int value) : x = value;
}

class Early {
  Early();
  Early.named();
  int value = 0;
  Early.late();
}

class Newer {
  int value = 0;
  new named();
  new();
  factory other() => Newer.named();
  Newer._();
}

class NewFactory {
  int value = 0;
  NewFactory._();
  factory() => NewFactory._();
}

class Primary.named(final int x, int y, int z, this.a) {
  final int a;
  final int sum = x + y;
  this : assert(x > 0, 'positive');
}

class Plain(final int x) {
  this;
}

class Blocky(final int x) {
  this {}
}

class Commented(final int x) {
  /// Documentation keeps the body.
  this;
}

class Empty {}

class Spaced {
}

class Kept {
  // A comment.
}

class Short;

mixin Mixed {}

extension Extended on int {}

extension type Wrapped(int value) {}

enum Level {
  low(1),
  high(2);

  const Level(this.value);
  const Level.other() : value = 0;
  final int value;
}

enum const Depth(final int value) {
  deep(1);
}

class Ordered {
  Ordered({this.a, required this.b, this.c = 1, required int d}) : e = d;
  Ordered.right({required this.b, this.a, this.c = 1}) : e = 0;
  final int? a;
  final int b;
  final int c;
  final int e;
}

class Sorted extends Ordered {
  Sorted({super.a, required super.b, required this.f}) : super.right();
  Sorted.wrong({super.c, super.a, required this.f}) : super.right(b: 1);
  final int f;
}

class Generic<T> {
  Generic({this.a, this.b});
  final T? a;
  final int? b;
}

class Specific extends Generic<int> {
  Specific({super.a, super.b, required this.c});
  final int c;
}

void ordered({int? a, required int b}) {}

class Unused {
  Unused(int a, int _, [@deprecated int? b]);
  Unused.used(int a) : assert(a > 0, '');
  Unused.body(int a) {
    print(a);
  }
  factory Unused.redirected(int a) = Unused.used;
  external Unused.outside(int a);
}

class Asserts {
  Asserts(this.a) {
    assert(a > 0);
    assert(b > 0, 'instance');
    assert(top > 0, 'top level');
    print(a);
    assert(a > 1);
  }
  Asserts.short(this.a) : assert(a > 0);
  factory Asserts.made(int a) {
    assert(a > 0, 'factory');
    return Asserts(a);
  }
  final int a;
  int get b => 1;
}

class AssertsOfType<T> {
  AssertsOfType(this.values, this.size) {
    assert(values.isEmpty, 'the type of the field changes');
    assert(size > 0, 'the type of the field stays');
  }
  final List<T> values;
  final int size;
}

int top = 1;

class Fixed {
  const Fixed();
  final int a = 1;
  static final int b = 2;
  final int c = 3, d = 4;
}

class FixedByList {
  const FixedByList(int seed) : a = seed, b = 1;
  final int a;
  final int b;
}

class FixedTwice {
  const FixedTwice() : a = 1;
  const FixedTwice.other() : a = 2;
  final int a;
}

@deprecated
class Old {
  Old();
  @deprecated
  Old.marked();
}

class OldFields {
  OldFields({this.a, @deprecated this.b, @deprecated this.c});
  @deprecated
  final int? a;
  final int? b;
  @deprecated
  final int? c;
}

class Made {
  Made(this.a);
  final int a;
  static Made one() => Made(1);
  static Made get two => Made(2);
  static Made known() => _known;
  static Made? maybe() => Made(3);
  static Made block() {
    print('made');
    return Made(4);
  }
  static T generic<T>(T value) => value;
  static final Made _known = Made(5);
}

class MadeOf<T> {
  static MadeOf<int> one() => MadeOf<int>();
}

class Suit {
  const Suit._(this.name);
  final String name;
  static const Suit hearts = Suit._('hearts');
  static const Suit spades = Suit._('spades');
}

class SuitWithIndex {
  const SuitWithIndex._(this.index);
  final int index;
  static const SuitWithIndex hearts = SuitWithIndex._(0);
  static const SuitWithIndex spades = SuitWithIndex._(1);
}

class SuitOutside {
  const SuitOutside._(this.name);
  final String name;
  static const SuitOutside hearts = SuitOutside._('hearts');
  static const SuitOutside spades = SuitOutside._('spades');
}

const SuitOutside clubs = SuitOutside._('clubs');

class SuitParent {
  const SuitParent._(this.name);
  final String name;
  static const SuitParent hearts = SuitParent._('hearts');
  static const SuitParent spades = SuitParent._('spades');
}

class SuitChild extends SuitParent {
  const SuitChild() : super._('child');
}

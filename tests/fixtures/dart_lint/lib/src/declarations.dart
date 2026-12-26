import 'dart:async';

untyped() {}

int typed(a, int b, _) => b;

get getter => 1;

set setter(value) {}

typedef old(int a);

typedef int OldWithType(a);

final inferred = 1;
final inferredList = [1];
final fromCall = typed(1, 2, 3);
final nothing = null;
var open = 1;
const fixed = 1;
_private(a) {}

void local() {
  inner() => 1;
  int other(a) => 1;
  inner();
  other(1);
}

class Members {
  Members(a, this.b, {c, void Function(int)? d}) {
    print([a, c, d]);
  }
  Members._(a) : b = 1 {
    print(a);
  }
  final b;
  var c = 1;
  final d = 'd';
  method() {}
  int withParameter(a) => 1;
  operator []=(int index, int value) {}
  operator [](int index) => 1;
  _hidden(a) {}
  static make() {}
}

class _Hidden {
  _Hidden(a) {
    print(a);
  }
}

typedef Nothing = void;

void wait() async {}
Nothing waitAlias() async {}
Future<void> waitWell() async {}
Stream<int> stream() async* {}
wait2() async {}

class Waits {
  void run() async {}
  void sync() {}
}

class WaitsAgain extends Waits {
  run() async {}
}

void main() async {}

abstract class OneMember {
  void run();
}

abstract class TwoMembers {
  void run();
  void stop();
}

abstract class OneGetter {
  int get value;
}

abstract class OneBody {
  void run() {}
}

abstract class OneOfTwo extends TwoMembers {
  void more();
}

abstract class OneWithField {
  int field = 0;
  void run();
}

typedef _Once = void Function();
typedef void _OnceOld();
typedef _Twice = void Function();
typedef _Generic<T> = void Function(T);

void callbacks(_Once a, _OnceOld b, _Twice c, _Twice d, _Generic<int> e) {}

class Fluent {
  int value = 0;
  Fluent add() {
    value++;
    return this;
  }

  Fluent self() => this;
  Fluent sometimes(int a) {
    if (a > 1) {
      return Fluent();
    }
    return this;
  }

  Object any() => this;
  Fluent operator +(Fluent other) => this;
}

class FluentChild extends Fluent {
  @override
  Fluent self() => this;
}

void flags(bool a, bool b) {}
void oneFlag(bool a) {}
void namedFlags({bool? a, bool? b}) {}
void nullableFlags(int a, bool? b, [bool c = false]) {}
void _hiddenFlags(bool a, bool b) {}
typedef Flags = void Function(bool a, bool b);

class Flagged {
  Flagged(this.a, this.b, bool c) {
    print(c);
  }
  Flagged._(bool a, bool b) : a = a && b, b = b;
  final bool a;
  final bool b;
  void method(bool a, bool b) {}
  void callback(void Function(bool, bool) call) {}
}

class FlaggedChild extends Flagged {
  FlaggedChild() : super._(true, true);
  @override
  void method(bool a, bool b) {}
  void callback(void Function(bool, bool) call) {}
}

class Converted {
  Converted(this.value);
  final Object value;
  Converted wrap() => Converted(this);
  Converted toWrapped() => Converted(this);
  Converted asWrapped() => Converted(this);
  Converted _toWrapped() => Converted(this);
  Converted tower() => Converted(this);
  Converted other() => Converted(value);
  Converted withParameter(int a) => Converted(this);
  Converted block() {
    return Converted(this);
  }
}

class Changed {
  int value = 0;
  void setValue(int a) {
    value = a;
  }

  void setThis(int a) => this.value = a;
  void add(int a) {
    value += a;
  }

  int setAndReturn(int a) => value = a;
  void setTwice(int a) {
    value = a;
    value = a;
  }

  void setOther(int a) {
    other = 1;
  }

  set other(int value) {}
  set both(int value) {}
  int get both => 1;
  static set alone(int value) {}
}

class ChangedChild extends Changed {
  set value(int value) {}
}

Null nullFunction() => null;
Null nullVariable = null;
Future<Null>? nullArgument;
final List<Null> nullList = <Null>[];
void Function(Null)? nullParameter;
Null Function()? nullReturn;

class NullMembers {
  Null field;
  Never? never;
  void method() {}
  int? other() => 1;
  FutureOr<void> later() {}
}

class NullMembersChild extends NullMembers {
  Null method() {}
  Null other() => null;
  Null later() {}
}

class Compared {
  int value = 1;
  @override
  bool operator ==(Object other) => (other as Compared).value == value;
  @override
  int get hashCode => value;
}

class Typed<T> {
  void parameters(int, String, value, [Typed, typed]) {}
  void withTypes(int int, void Function(num) call) {}
  void generic<num, S>() {}
}

void caught() {
  try {
    print(1);
  } on Exception catch (Object) {
    print(2);
  }
}

class Repeated {
  int get value => 1;
  set value(int value) {}
  void method(int a, {int b = 1}) {}
  int calculate() => 1;
  int documented() => 1;
}

class RepeatedChild extends Repeated {
  @override
  int get value => super.value;
  @override
  set value(int value) => super.value = value;
  @override
  void method(int a, {int b = 1}) {
    super.method(a, b: b);
  }

  @override
  int calculate() {
    return super.calculate() + 1;
  }

  /// Documentation is a reason to override.
  @override
  int documented() => super.documented();
  @override
  String toString() => super.toString();
}

class RepeatedOther extends Repeated {
  @override
  void method(int a, {int b = 2}) => super.method(a, b: b);
  @override
  @deprecated
  int calculate() => super.calculate();
}

class Documented {
  Documented(
    /// The first value.
    untyped,

    /// The second value.
    @pragma('second')
    int unused,
    // A plain comment.
    other,
  ) {
    print([untyped, other]);
  }
  Documented.flags(
    /// The first flag.
    this.a,

    /// The second flag.
    this.b,
  );
  bool a = true;
  bool b = true;
}

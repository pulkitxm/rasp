int parameters(int a, int b, {int? c, int d = 1}) {
  a = 1;
  b++;
  c ??= 2;
  d += 1;
  return a + b + c + d;
}

void parametersInside(int a, List<int> b) {
  void inner() {
    a = 2;
  }

  b[0] = 1;
  (int c) {
    c = 3;
  }(a);
  inner();
}

void variables(List<int> values, (int, int) pair) {
  var a = 1;
  int b = 2;
  var c = 1;
  c++;
  final d = 3;
  const e = 4;
  var f = 1, g = 2;
  f = 2;
  int h;
  h = 1;
  late int i;
  i = 1;
  var j = 1;
  var (k, l) = pair;
  final (m, n) = pair;
  var (o, p) = pair;
  o = 2;
  void change() => j = 2;
  for (var q = 0; q < 1; q++) {
    print(q);
  }
  for (var r in values) {
    print(r);
  }
  for (int s in values) {
    s = 1;
    print(s);
  }
  for (final t in values) {
    print(t);
  }
  for (var (u, v) in [pair]) {
    print([u, v]);
  }
  for (final (w, x) in [pair]) {
    print([w, x]);
  }
  if (pair case (var y, final z)) {
    print([y, z]);
  }
  change();
  print([a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p]);
}

class Joined {
  int field = 0;
  static int shared = 0;
  int get getter => 1;
  set getter(int value) {}

  int own() {
    field = 1;
    return field;
  }

  int increased() {
    field++;
    return field;
  }

  int accessors() {
    getter = 1;
    return getter;
  }

  int twice() {
    field = 1;
    field = 2;
    return field;
  }

  int prefixed() {
    Joined.shared = 1;
    return Joined.shared;
  }

  int prefixedIncreased() {
    Joined.shared++;
    return Joined.shared;
  }

  int other(Joined joined) {
    joined.field = 1;
    return joined.field;
  }

  int unrelated(Joined joined) {
    joined.field = 1;
    return field;
  }
}

class JoinedOf<T> {
  T? value;
  int count = 0;

  T? substituted() {
    value = null;
    return value;
  }

  int plain() {
    count = 1;
    return count;
  }
}

int joined(int start) {
  var a = start;
  if (start > 1) {
    a = 2;
    return a;
  }
  a += 1;
  return (a);
}

class Selves {
  int a = 1;
  int b = 1;

  void run(Selves other) {
    a = a;
    a = b;
    a = other.a;
    other.a = other.a;
    this.b = b;
  }
}

String buffers(List<String> values, int count) {
  var text = '';
  for (final value in values) {
    text += value;
  }
  for (var i = 0; i < count; i++) {
    text += '$i';
  }
  while (text.length < 9) {
    text = text + 'x';
  }
  for (final value in values) {
    var inner = '';
    inner += value;
    print(inner);
  }
  var sum = 0;
  for (var i = 0; i < count; i++) {
    sum += i;
  }
  return '$text$sum';
}

class ConstantValues {
  final int notStatic = 1;
  static final int number = 1;
  static final list = const <int>[1];
  static final mutable = <int>[1];
}

final topNumber = 1;
final topText = 'a' 'b';
final topSum = 1 + 2 * 3;
final topCall = DateTime.now();
final topDouble = double.infinity;
final topDuration = const Duration(seconds: 1);
final topList = [1];
final topRecord = (1, 'a');

void constants(int a) {
  final one = 1;
  final two = one;
  final three = topNumber;
  final four = a;
  final int five = 5, six = 6;
  final int seven = 7, eight = a;
  final nine = '$a';
  final ten = '${1}';
  const eleven = 1;
  final twelve = eleven + 1;
  final negative = -1;
  final type = int;
  print([one, two, three, four, five, six, seven, eight, nine, ten]);
  print([twelve, negative, type]);
}

int get accessor => 1;
set accessor(int value) {}

int throughAccessor() {
  accessor = 1;
  return accessor;
}

class AccessorsOf<T> {
  T? get value => null;
  set value(T? value) {}
  int get count => 1;
  set count(int value) {}

  T? substituted() {
    value = null;
    return value;
  }

  int plain() {
    count = 1;
    return count;
  }
}

class GetterOnly extends Joined {
  @override
  int get field => 1;

  int split() {
    field = 1;
    return field;
  }
}

class PrimaryField(var int count) {
  int run() {
    count = 1;
    return count;
  }
}

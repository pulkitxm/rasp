import 'dart:async';

void asserts(int a) {
  assert(a > 0);
  assert(a > 0, 'positive');
}

List<Object?> elements(bool a, bool b) => [
  a ? 1 : 2,
  (a ? 1 : 2),
  a ? 1 : null,
  if (a) b ? 1 : 2,
  for (final c in [1]) a ? c : 2,
  [a ? 1 : 2].length,
  (a ? 1 : 2) + 1,
];

Map<int, int> entries(bool a) => {1: a ? 1 : 2};

Object literals(bool a, bool b) => [
  a ? true : b,
  a ? b : false,
  a ? true : false,
  a ? b : a,
];

void calls(void Function()? a, void Function(int)? b, int Function()? c) {
  if (a != null) a();
  if (a != null) {
    a();
  }
  if (a != null) {
    a();
  } else {
    print(1);
  }
  a != null ? a() : null;
  a == null ? null : a();
  a != null ? a!() : null;
  null != a ? a!() : null;
  a != null ? b!(1) : null;
  if (a != null) {
    a!();
  }
  if (b != null) b!(1);
  if (b != null) {
    b!(1);
  } else {
    print(2);
  }
  if (b != null) {
    b(1);
    print(1);
  }
  final d = c != null ? c() : null;
  print(d);
}

void alwaysTrue(int a, bool b) {
  if (true) {
    print(1);
  }
  if (1 == 1) {
    print(2);
  }
  if (b && true) {
    print(3);
  }
  while (true) {
    if (a > 1) {
      break;
    }
  }
  if (a == 1) {
    print(4);
  }
}

void comparisons(bool a, bool? b, Object c, int d) {
  if (a == true) {
    print(1);
  }
  if (false != a) {
    print(2);
  }
  if (b == true) {
    print(3);
  }
  if (c == true) {
    print(4);
  }
  if (d.isEven == true) {
    print(5);
  }
  if ((d > 1) == false) {
    print(6);
  }
}

void even(int a, double b, num c) {
  print([
    a % 2 == 0,
    a % 2 == 1,
    a % 2 != 0,
    a % 3 == 0,
    b % 2 == 0,
    0 == a % 2,
    3 % 2 == 0,
    c % 2 == 0,
  ]);
}

class OwnError extends Error {}

class OwnException implements Exception {}

class DeepError extends OwnError {}

typedef AliasError = StateError;

void errors() {
  try {
    print(1);
  } on Error {
    print(2);
  } on ArgumentError catch (e) {
    print(e);
  } on OwnError catch (e) {
    print(e);
  } on DeepError {
    print(3);
  } on AliasError {
    print(4);
  } on OwnException {
    print(5);
  } on Exception catch (e) {
    print(e);
  } on Object {
    print(6);
  }
}

void catches(Object Function() run) {
  try {
    run();
  } catch (e) {
    print(e);
  }
  try {
    run();
  } catch (e) {
    rethrow;
  }
  try {
    run();
  } catch (e) {
    throw StateError('$e');
  }
  try {
    run();
  } catch (e) {
    throw StateError('unused');
  }
  try {
    run();
  } catch (e, s) {
    Error.throwWithStackTrace(e, s);
  }
  try {
    run();
  } on Object catch (e) {
    print(e);
  }
  try {
    run();
  } catch (_) {}
  try {
    run();
  } catch (e) {
    try {
      run();
    } catch (_) {
      rethrow;
    }
  }
}

Future<int> futures(Future<int> Function() run) {
  try {
    return run();
  } catch (e, s) {
    return Future<int>.error(e, s);
  }
}

import '../lib/other.dart';
import '../../lint/lib/html.dart';
import 'package:a/lib/b.dart';

void loops(bool a, List<int> b) {
  if (a) return;
  if (a)
    return;
  if (a) {
  } else
    return;
  if (a) return; else return;
  if (a) {
  } else if (a) return;
  if (a) {
  } else ;
  if (a &&
      a) return;
  for (;;) break;
  for (;;) {
    ;
  }
  while (a) loops(a, b);
  while (a) ;
  do loops(a, b); while (a);
  for (var x in b) x;
  ;
}

int? jumps(bool a) {
  try {
    return 1;
  } catch (e) {
  } on Exception {
    // reason
  } catch (_) {
  } finally {
    return 2;
  }
  while (a) {
    try {
    } finally {
      if (a) break;
      if (a) continue;
      for (;;) {
        break;
      }
      switch (a) {
        case true:
          break;
        default:
          continue;
      }
      () {
        return 1;
      }();
    }
  }
  outer:
  while (a) {
    try {} finally {
      while (a) {
        break outer;
      }
      inner:
      while (a) {
        while (a) {
          continue inner;
        }
      }
    }
  }
  try {
    1;
  } catch (e) {
    throw e;
  }
  try {
    1;
  } catch (e) {
    if (a) {
      throw (e);
    }
    try {
      1;
    } catch (f) {
      throw e;
    }
    () => throw e;
    jumpsWith(throw e);
  }
}

void jumpsWith(Object o) {}

class A {
  int? x;
  A? next;
  static int? s;

  void assign(int? local, A other) {
    if (x == null) x = 1;
    if (null == x) {
      x = 1;
    }
    if (this.x == null) {
      x = 1;
    }
    if (next?.x == null) {
      next!.x = 1;
    }
    if (other.x == null) other.x = 1;
    if ((local == null)) (local = 1);
    if (local == null) {
      local = 1;
      local = 2;
    }
    if (local == null) local = 1; else local = 2;
    if (local != null) local = 1;
    if (local == null) local ??= 1;
    if (A.s == null) A.s = 1;
    if (next!.x == null) next!.x = 1;
    if (other.next!.x == null) {
      {
        other.next!.x = 1;
      }
    }
  }
}

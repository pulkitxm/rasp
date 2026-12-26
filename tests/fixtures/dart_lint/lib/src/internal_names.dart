import 'meta.dart' as meta;

class _P {}

@meta.internal
class A {
  A(_P a);
}

const internal = 1;

@internal
class B {
  B(_P a);
}

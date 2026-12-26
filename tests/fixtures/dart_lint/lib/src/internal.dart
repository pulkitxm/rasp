import 'meta.dart';

class _P {}

@internal
class A {
  final _P? p;
  A(this.p);
  A.a(_P a);
  factory A.b(_P a) => A(a);
  void m(_P a) {}
}

@internal
class B(final _P p) {
  B.x(_P a) : this(a);
}

@internal
extension type C(_P p) {
  C.a(_P a) : this(a);
}

@internal
enum D {
  a(null);
  const D(_P? a);
}

@internal
class E<T extends _P> {
  static _P? f;
  E({required _P a});
}

@Deprecated('')
@internal
class F {
  F(_P a);
}

class G {
  G(_P a);
}

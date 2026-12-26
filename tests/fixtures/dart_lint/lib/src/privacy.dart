class _P {}

typedef _T = int;

mixin _M {}

enum _E { a }

class A<T extends _P> extends _P with _M implements _P {
  _P? a;
  _P _b = _P(), c = _P();
  static _P s = _P();
  final d = _P();
  _P get e => _P();
  set f(_P x) {}
  _P m<U extends _P>(_P a, [_P? b]) {
    _P x = a;
    return x;
  }

  _P _n(_P a) => a;
  List<_P> l = [];
  A(_P a, {_P? b, required this.a, this._b2});
  A._(_P a);
  _P? _b2;
  Map<int, List<_P>> Function(_P x, {_P y}) g = (_P z, {_P? y}) => {};
  void h(_P cb(_P x)) {}
  (_P, {_P x}) r = (_P(), x: _P());
  operator +(_P x) => 1;
  void o({_P? q}) {}
  _T? t;
  _E? e2;
}

class B extends A {
  B(_P a, {super.a, super.b}) : super(a);
  B.x(this.t) : super(_P());
  _T? t;
}

class _C {
  _P? a;
}

mixin M<T extends _P> on _P implements _P {
  _P? a;
}

enum E with _M {
  a;

  _P get b => _P();
}

extension X on _P {
  _P get b => this;
}

extension on int {
  _P get b => _P();
}

extension type ET(_P a) {
  _P get b => a;
}

extension type ET2._(_P a) {}

_P f(_P x, {_P? y}) => x;
_P _g(_P x) => x;
typedef F = _P Function(_P x);
typedef G = _P;
typedef H = List<_P>;
typedef _P I(_P x);
typedef F2<T extends _P> = void Function<X extends _P>();
class CA = _P with _M;
class CB<T extends _P> = Object with _M;
_P v = _P();
_P _v = _P(), w = _P();
void ff<T extends _P>() {}
void fg(void Function(_P) x, void y(_P x)) {}

class Y1._(_P a);

class Y2._(final _P a);

class Y3(final _P _a);

extension type X3(_P _a) {}

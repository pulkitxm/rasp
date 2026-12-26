void g(int a) {
  for (var (Foo, _g) in [(1, 2)]) {}
  for (final (Fee, _g) in [(1, 2)]) {}
  final Bar = 1;
  var (Har, i) = (1, 2);
  switch ((1, 2)) {
    case (var Jar, final Kar):
  }
  var Lar = switch ((1, 2)) { (var Mar, final Nar) => 1 };
  [for (var (Oar, _p) in [(1, 2)]) 1];
  if ((1, 2) case (var Qar, _) || (_, var Qar)) {}
  switch ((One: 1, Two: 2)) {
    case (:var One, :final Two):
  }
  var (:One, :Two) = (One: 1, Two: 2);
  var (One: Three, Two: __) = (One: 1, Two: 2);
  if (a case Fif) {}
  if (a case int Sev) {}
  if ([a] case [...var Eig]) {}
  if (a case final __) {}
  if (a case final int ___) {}
  (Har, i) = (1, 2);
}

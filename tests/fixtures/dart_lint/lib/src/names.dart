import 'dart:async' as Async;
import 'dart:convert' as _convert;
import 'dart:io' as good_name;
import 'dart:math' as _;

const BAD = 1, good = 2, _bad_one = 3, _good1 = 4;
final Bad = 1;
var one_two = 1;
int Function_(int Value, {int? Named}) => 1;
void set Setter(int v) {}

enum lower { ONE, two, three_four }

class bad_class {
  static const FIELD = 1;
  static const _k = 1;
  int Field = 1;
  int Method() => 1;
  bad_class.Named();
  bad_class._();
  bad_class.ok(int this.Field, int __, int _x);
  int operator +(int Other) => 1;
}

class $Dollar {}

class _Private {}

class lowerAlias = Object with _Mixin;

mixin _Mixin {}
mixin bad_mixin {}
extension lowerExtension on int {}
extension on String {}
extension type lowerType(int V) {}
typedef lowerDef = int;
typedef void OldStyle(int a);
typedef int lower_old();

void locals() {
  var _local = 1;
  const LOCAL = 1;
  final _ = 1, __ = 2;
  for (var _i = 0; _i < 1; _i++) {}
  for (var _e in [1]) {}
  for (final Item in [1]) {}
  int _inner(int _p) => 1;
  try {} catch (_e, _s) {
    _e;
  }
  try {} catch (Error) {
    1;
  }
  var record = (First: 1, second: 2);
  ({int Named, int ok}) typed = (Named: 1, ok: 1);
  (int Positional, int) positional = (1, 2);
  if (record case (First: var Pattern, second: _)) {}
  final (_a, Bb) = (1, 2);
  var [_, __, _c, ...Rest] = [1, 2, 3];
  if (typed case (:var Named, ok: final int Ok)) {}
  if (typed case (Named: 1, :final ok)) {}
  switch (record) {
    case (:final First, second: int _d):
      First;
  }
  for (final (_f, G) in [(1, 2)]) {}
  (_a, Bb) = (3, 4);
  locals_(void callback(int Inner)) {}
}

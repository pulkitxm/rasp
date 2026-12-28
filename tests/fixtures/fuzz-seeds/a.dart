// License
library a;
import 'dart:async' show Future, Stream hide Timer;
import 'package:x/x.dart' as x deferred;
part 'a.g.dart';
/// Doc [User]
@immutable
abstract base class User<T extends Object> extends Base with A, B implements C {
  final int id; late final String? name; static const xs = <int>[1, 2, ...rest, if (a) 3 else 4, for (var i in b) i];
  const User(this.id, {required this.name, super.key, int n = 3}) : assert(id > 0), super();
  User.named([int? a, String b = 'x']) : id = a ?? 0; factory User.of(Map m) => User(m['id'] as int, name: null);
  int get size => 1; set size(int v) { }
  @override bool operator ==(Object other) => other is User && other.id == id;
  Future<void> go(void Function(int, {String s}) cb) async {
    for (var i = 0; i < 10; i++) { if (i == 3) continue; else break; }
    await for (final e in stream) { yield e; } while (true) { } do { x++; } while (x < 5);
    switch (v) { case 1: case 2: print('a'); break; case int n when n > 3: default: }
    final r = switch (v) { 1 || 2 => 'a', (int a, :var b) => 'b', [_, ...] => 'c', _ => throw E() };
    try { } on A catch (e, s) { rethrow; } finally { }
    var s = 'a $id ${name!.length}' "b" r'raw\n' '''multi
line'''; list..add(1)..add(2); a?.b?[0] ??= c ? d : e; var f = (x) => x + 1; ({int a, String b}) rec = (a: 1, b: '');
  }
}
enum Color { red(1), green(2); const Color(this.n); final int n; }
mixin M on Base { } extension E on String { int get l => length; } typedef F<T> = void Function(T); sealed class S {}
extension type Id(int i) implements int {} /* block */

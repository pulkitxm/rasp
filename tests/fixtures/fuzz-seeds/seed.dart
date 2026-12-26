// @dart=3.0
library store;

import 'dart:async';
import 'package:meta/meta.dart' as meta show immutable hide required;

part 'other.g.dart';

/// Keeps values.
@immutable
abstract class Store<K extends Object, V> extends Base<K> with Mixed implements Shape {
  const Store(this.values, {required this.name, super.key, int? limit}) : assert(limit != 0), limit = limit ?? 3;
  factory Store.empty() => const Other({}, name: 'a');

  final Map<K, V> values; // by key
  final String name;
  late final int limit;
  static const names = <String>['one', "two", '''three
  lines'''];

  V? operator [](K key) => values[key];
  int get count => values.length;
  set count(int value) {}

  Future<void> run(Stream<int> input, [int times = 2]) async {
    await for (final value in input) {
      if (value case > 1 && < 9 when value.isEven) {
        print('$value ${names[0].toUpperCase()} \$');
      } else {
        continue;
      }
    }
    final text = switch (times) { 0 => 'none', 1 || 2 => 'few', _ => 'many' };
    var list = [for (var i = 0; i < 3; i++) if (i.isOdd) i else ...[1, 2], ...?null];
    list
      ..add(1)
      ..sort((a, b) => a.compareTo(b));
    try {
      throw StateError(text);
    } on StateError catch (error, stack) {
      rethrow;
    } finally {
      /* nothing */
    }
  }
}

enum Direction { north('n'), south('s'); const Direction(this.letter); final String letter; }
typedef Convert<T> = T Function(String text, {int? base});
(int, {String name}) pair() => (1, name: 'a');

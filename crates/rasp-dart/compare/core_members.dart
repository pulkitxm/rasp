import 'dart:mirrors';
import 'dart:async';

void main() {
  final core = currentMirrorSystem().findLibrary(#dart.core);
  final asy = currentMirrorSystem().findLibrary(#dart.async);
  final names = {'Future', 'Stream', 'FutureOr'};
  final all = <String, ClassMirror>{};
  for (final d in core.declarations.values)
    if (d is ClassMirror && !d.isPrivate)
      all[MirrorSystem.getName(d.simpleName)] = d;
  for (final d in asy.declarations.values)
    if (d is ClassMirror && names.contains(MirrorSystem.getName(d.simpleName)))
      all[MirrorSystem.getName(d.simpleName)] = d;
  final object = reflectClass(Object).instanceMembers.keys
      .map(MirrorSystem.getName)
      .toSet();
  for (final n in all.keys.toList()..sort()) {
    try {
      final found = <String>{};
      final seen = <ClassMirror>{};
      void visit(ClassMirror c) {
        c = c.originalDeclaration as ClassMirror;
        if (!seen.add(c)) return;
        for (final d in c.declarations.values) {
          if (d is MethodMirror &&
              !d.isStatic &&
              !d.isConstructor &&
              !d.isPrivate &&
              !d.isOperator)
            found.add(MirrorSystem.getName(d.simpleName).replaceAll('=', ''));
          if (d is VariableMirror && !d.isStatic && !d.isPrivate)
            found.add(MirrorSystem.getName(d.simpleName));
        }
        for (final i in c.superinterfaces) visit(i);
        final s = c.superclass;
        if (s != null) visit(s);
      }

      visit(all[n]!);
      final m = found.difference(object).toList()..sort();
      print([n, ...m].join(' '));
    } catch (e) {
      print('ERR $n $e');
    }
  }
}

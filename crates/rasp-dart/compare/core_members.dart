import 'dart:mirrors';

Iterable<String> publicNames(ClassMirror type) => type.declarations.values
    .where((member) => !member.isPrivate)
    .where(
      (member) => switch (member) {
        MethodMirror() => !member.isStatic && !member.isConstructor,
        VariableMirror() => !member.isStatic,
        _ => false,
      },
    )
    .map((member) {
      final name = MirrorSystem.getName(member.simpleName);
      final isVoid =
          member is MethodMirror &&
          !member.isSetter &&
          member.returnType == currentMirrorSystem().voidType;
      return isVoid ? '$name:void' : name;
    });

Set<String> members(ClassMirror type, [Set<ClassMirror>? visited]) {
  final original = type.originalDeclaration as ClassMirror;
  final seen = visited ?? {};
  if (!seen.add(original)) return {};
  return {
    ...publicNames(original),
    for (final parent in original.superinterfaces) ...members(parent, seen),
    if (original.superclass case final parent?) ...members(parent, seen),
  };
}

Iterable<ClassMirror> types(Symbol library) => currentMirrorSystem()
    .findLibrary(library)
    .declarations
    .values
    .whereType<ClassMirror>()
    .where((type) => !type.isPrivate);

void main() {
  final object = members(reflectClass(Object));
  final all = {
    for (final type in types(#dart.async).where(
      (type) => const [#Future, #Stream, #FutureOr].contains(type.simpleName),
    ))
      MirrorSystem.getName(type.simpleName): type,
    for (final type in types(#dart.core))
      MirrorSystem.getName(type.simpleName): type,
  };
  for (final name in all.keys.toList()..sort()) {
    final own = members(all[name]!).difference(object).toList()..sort();
    print([name, ...own].join(' '));
  }
}

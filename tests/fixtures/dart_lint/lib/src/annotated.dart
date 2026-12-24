@TestOn('vm')
@Deprecated('')
import 'dart:math';

@pragma('dart2js:late:trust')
import 'dart:io';

class Target {
  const Target(Set<Object> kinds);
}

enum TargetKind { library, classType }

class TestOn {
  const TestOn(String name);
}

@pragma('dart2js:late:trust')
class A {}

@pragma("dart2js:" 'late:trust')
void f() {}

@pragma('vm:entry-point')
void g() {}

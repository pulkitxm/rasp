// @dart=3.6
void f(int a, int b) {}
void g(int a,
    int b) {}
void h({int? a,
    int? b}) {}
void i(int a, void Function() b) {}
void j([
  int? a,
  int? b
]) {}

enum E { a, b }

enum F {
  a,
  b
}

class A {
  A(this.a,
      this.b);
  final int a, b;
}

void main() {
  f(1,
      2);
  f(1, 2);
  f(
    1,
    2
  );
  i(1, () {
    f(1, 2);
  });
  i(
      1, () {
    f(1, 2);
  });
  f(1, [
    1,
  ].length);
  var a = [1,
    2];
  var b = [
    1, 2, 3
  ];
  var c = {
    'a': 1,
    'b': 2
  };
  var d = {1, 2,
    3};
  assert(a.isEmpty,
      'long');
  assert(
    b.isEmpty && c.isEmpty && d.isEmpty
  );
  print([
    for (var x in a)
      x
  ]);
}

class A<T> {
  A();
  A.b(int x) {
    if (x == 1 &&
        x == 2) return;
    if (x == 1) return;
    if (x ==
        1) {
      return;
    }
    /** l */
    void l() {}
    /** v */
    int v = 1;
    /** c */
    x++;
    l();
    v;
  }
  void f(void Function<T>() callback, T g<T>()) {}
  void Function<T>()? field;
  void Function<T>() get h => throw 1;
  static void Function<T>()? sf;
  static void s(void Function<T>() callback) {}
  void body() {
    void Function<T>()? local;
    local;
    <S>() {
      void Function<S>()? local;
      local;
      void lf<S>() {}
      lf();
      <T, S>() {};
    };
  }
}
extension type E<T>(T v) {
  void f<T>() {}
}
typedef F<T> = void Function<T>(void Function<T>());
class C<T> extends A<void Function<T>()> {}
void top<T>(void Function<T>() f) {}
mixin low {}
late var a = 1, b = 2;
class L { static late var a = 1, b = 2; late var c = 1; static late int d, e = 1; static final g = 2;
  int z; int? y; var w;
  L.b({this.z = null, this.y = null, this.w = null, int? q = null, q1 = null, dynamic q2 = null});
}
var n = null ?? null;
var n1 = null ?? 1;
var n2 = 1 ?? null ?? 3;
var t = A.new;
var t1 = A<int>.new();
var t2 = new A.new();
var s1 = '''\
a\'b''';
var s2 = '''  \
a''';
var s3 = ''' \ 
a''';
var s4 = """\	
a""";
var s5 = '''a\
b''';

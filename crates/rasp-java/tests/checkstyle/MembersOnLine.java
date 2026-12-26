package a;

class MembersOnLine {
  class A { int a; }
  class B { class C { int a; } }
  class D { int b; class C { int a; } }
  class E { class C { int a; } int b; }
  class F { class C { } int b; }
  class G { class C { } class D { } }
  class H { class C { int a; } class D { } }
  class I { void x() { } class D { } }
  class J { void x() { a(); } class D { } }
  class K { { a(); } class D { } }
  class L { ; class D { } }
  class M { ; class D { } int a; }
  N a = new N() { class C { } };
  N b = new N() { class C { int a; } };
  N c = new N() { class C { int a; } int b; };
  N d = new N() { class C { } int b; };
  N e = new N() { int b; class C { } };
  N f = new N() { interface C { int a = 1; } };
  N g = new N() { interface C { void a(); } };
  N h = new N() { interface C { } };
  N i = new N() { class C { void a() { } } };
  N j = new N() { class C { void a() { a(); } } };
  N k = new N() { void a() { class C { int a; } } };
  N l = new N() { void a() { class C { int a; } b(); } };
  N m = () -> { class C { int a; } };
  N n = () -> { class C { int a; } int b; };
  void a() { class C { int a; } int b; }
  void b() { b(); class C { int a; } }
  void c() { class C { int a; } class D { } }
  void d() { x(() -> { class C { int a; } }); }
  enum O { A { class C { int a; } } }
  enum P { A { class C { int a; } }; }
  enum Q { A { class C { int a; } int b; }; int c; }
  N p = new N() { class C {
    int a; } };
  N q = new N() { class C { int a;
    } };
  N r = new N() { int a() { return 1; } class C { } };
  N s = new N() { class C { } class D { } };
  N t = new N() { class C { int a; } class D { } };
  N u = new N() { class C { int a; } class D { int a; } };
  N v = new N() { enum C { A } };
  N w = new N() { enum C { A; } };
  N x = new N() { record C(int a) { } };
}

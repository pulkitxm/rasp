package l;
import java.util.*;
import java.util.stream.*;
class Foo { Foo f; Foo[] fs; static Foo S; final Foo fin = null; Bar bar; int len; String str; Foo getF() { return f; } Bar getBar() { return bar; } Foo[] getFs() { return fs; } String getStr() { return ""; } boolean isOk() { return true; } int getN() { return 1; } Integer getI() { return 1; } Foo f() { return f; } void setF(Foo f) { } static Foo getInst() { return S; } List<Foo> getList() { return null; } void getVoid() {} Foo getX(int i) { return this; } Object getObj() { return null; } FooBuilder getBuilder() { return null; } Unknown getUnk() { return null; } Runnable getRun() { return null; } }
class Bar { Foo foo; Bar b; Foo getFoo() { return foo; } Bar getB() { return b; } Object getO() { return null; } BarFactory getBarFactory() { return null; } }
class FooBuilder { Foo getFoo() { return null; } Bar getBar() { return null; } } class BarFactory { Bar getBar() { return null; } Foo foo; }
class L extends Foo {
  Foo own; final Foo fown = new Foo(); final Foo fin2; Bar factory; final Bar fb = own.getBar(); static Bar sb; enum En { A; Bar bar; Bar getBar() { return bar; } }
  L(Foo p) { fin2 = p.getF(); this.own = p; fin2.getBar().getFoo(); own.getBar().getFoo(); }
  Object m(Foo p, Foo... q) {
    p.getBar(); p.getBar().getFoo(); p.getBar().getFoo().getBar(); int z = p.getBar().foo.len; z = p.bar.foo.f.len; p.bar.foo = null; p.bar.foo.f = p;
    Bar b = p.getBar(); b.getFoo(); b.getFoo().getBar(); b.foo.hashCode(); z = b.foo.len; Foo k = b.getFoo(); k.getBar(); k.bar.b = null; Foo k2 = b.getFoo(); use(k2); Foo k3 = b.foo; k3.len = 1;
    Bar c = b; c.getFoo().len++; Bar d; d = p.bar; d.getFoo(); d = new Bar(); d.getFoo(); if (z > 1) d = b.getB(); d.getFoo().getBar();
    for (Foo x : p.getBar().getFoo().getList()) { x.getBar(); x.getBar().getFoo(); x = null; x.getBar().getB(); }
    for (Foo x : q) { x.getBar(); x.bar.getFoo(); }
    Foo cur = p; while (cur.getBar() != null) { cur = cur.getBar().getFoo(); cur = cur.getF(); if (cur == null) cur = cur.f; else cur = cur.bar.foo; }
    p.getStr().length(); p.getBar().getFoo().getStr().trim(); p.getBar().getFoo().isOk(); p.getBar().getFoo().getN(); p.getBar().getFoo().getI(); if (p.getBar().getFoo() == null) { } if (null != p.getBar().foo) { } if (p.getBar().getFoo() instanceof Foo) { } if (p.getBar().getO() instanceof Foo ff && ff.getBar().getFoo() != this) { ff.getBar().getFoo(); }
    p.getF().getF().getF().getBar(); p.f().f().getBar(); p.getX(1).getBar().getFoo(); p.getList().get(0).getBar().getFoo(); p.getList().stream().map(y -> y.getBar().getFoo()).map(Foo::getBar).collect(Collectors.toList()).get(0).getFoo().getBar();
    p.getFs()[0].getBar().getFoo(); p.fs[0].bar.foo = null; int ln = p.fs.length + p.getBar().getFoo().fs.length; q[0].bar.getFoo().getBar();
    p.getBuilder().getFoo().getBar().getFoo(); p.getBar().getBarFactory().getBar().getFoo(); factory.getFoo().getBar(); this.factory.getFoo().getBar(); super.getBar().getFoo(); this.getBar().getFoo(); getBar().getFoo(); L.this.getBar().getFoo(); Foo.getInst().getBar().getFoo(); Foo.S.getBar().getFoo(); l.Foo.S.bar.foo.len = 1; En.A.getBar().getFoo(); En.A.bar.foo = null; sb.getFoo().getBar();
    (p.getBar()).getFoo(); ((Bar) p.getBar().getFoo().getBar()).getFoo().getBar(); (p.getBar().getFoo()).getBar(); ((p.getBar().bar())).x(); (z > 1 ? p.getBar() : b).getFoo().getBar(); new Foo().getBar().getFoo(); new Foo().bar.foo.len = 1; new Foo() { }.getBar().getFoo(); "a".getClass().getPackage().getName();
    p.getUnk().getFoo().getBar(); p.getUnk().foo.bar = 1; Unknown.getFoo().getBar(); Unknown un = p.getUnk(); un.getBar(); u.v.w.getX(); p.getRun().getClass().getPackage().getSpecificationTitle();
    Bar r1 = p.getBar().getB(); r1.getFoo(); return r1; }
  Unknown use(Object o) { return o; }
  Foo ret(Foo p) { if (p.len > 1) return p.getBar().getFoo(); if (p.len > 2) throw p.getBar().getFoo(); use(p.getBar().getFoo()); new L(p.getBar().getFoo()); Foo[] a = { p.getBar().getFoo() }; Foo e = p.getBar().getFoo(), g = p.getBar().foo; try (Foo tr = p.getBar().getFoo(); Foo tr2 = p.bar.foo) { tr.getBar(); } catch (RuntimeException x) { x.getCause().getCause(); x.getCause().getStackTrace(); x = null; x.getCause(); } int n = 0; n++; ++n; n += p.getBar().getFoo().len; for (n = 0, a[0] = p.getBar().getFoo(); ; p.getBar().getFoo(), n++) { } }
  void sw(Foo p, int i) { switch (i) { case 1 -> p.getBar().getFoo(); case 2 -> { p.getBar().getFoo(); } default -> p.getBar().getFoo().setF(null); } int q = switch (i) { case 1 -> p.getBar().getFoo().len; default -> { yield p.getBar().getFoo().getN(); } }; Runnable r = () -> p.getBar().getFoo(); java.util.function.Supplier<Foo> s = () -> p.getBar().getFoo(); java.util.function.Function<Foo, Foo> f = z -> { Foo o = z.getBar().getFoo(); return o; }; java.util.function.Supplier<Bar> t = p.getBar().getFoo()::getBar; Class<?> c = p.getClass().getComponentType().getComponentType(); }
  record Rc(Foo a, Bar b) { Rc { a.getBar().getFoo(); a = a.getF(); a.getBar(); } void m() { a.getBar().getFoo(); this.a.getBar(); b.getFoo().getBar(); a().getBar().getFoo(); } }
  Map<String, Foo> map; void coll(Map<String, List<Foo>> mm, org.w3c.dom.Node nn, Iterator<Foo> it) { mm.get("").get(0).getBar().getFoo(); for (Map.Entry<String, List<Foo>> en : mm.entrySet()) { en.getValue().get(0).getBar(); en.getKey().isEmpty(); } nn.getChildNodes().getLength(); nn.getParentNode().getParentNode().getFirstChild(); nn.getOwnerDocument().getDocumentElement().getAttributes().getLength(); it.next().getBar().getFoo(); map.get("").getBar().getFoo(); java.util.Calendar.getInstance().getTime().getTime(); }
  <T extends Foo, U> void gen(T t, U u, List<? extends Foo> l) { t.getBar().getFoo(); l.get(0).getBar().getFoo(); t.getF().getF(); t.getBar().getClass().getName(); }
  Bar guarded(Foo p) { Bar b = null; try { b = p.getBar(); b.getFoo(); } finally { b.getFoo().getBar(); } if (b != null && b.getFoo() != null) { synchronized (this) { b = own.bar; } b.getFoo(); } own = p.getF(); own.getBar(); use(own); own.getBar(); return b; }
}

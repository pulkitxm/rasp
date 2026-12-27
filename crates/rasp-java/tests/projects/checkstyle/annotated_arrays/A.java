class A {
  Map<String, Argument<?> @Nullable []> a;
  Map<String, Argument<?> > b;
  Map<Argument<?> @Nullable [], String> c;
  Map<String, List<Argument<?> @Nullable []>> d;
  <T extends List<?> & B> void f() {}
  Map<String, Argument<?> /* x */> e;
  void g() { h((Map<String, List<?> @N []>) x); }
  Argument<?> @Nullable [] i;
  Map<@N List<?> [], String> j;
  Object k = new HashMap<String, List<?> @N []>();
}

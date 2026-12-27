class A {
  /**
   * Text.
   * @throws x.y.FooException one
   * @throws FooException two
   */
  public void a() throws x.y.FooException, FooException { }
  /**
   * Text.
   * @throws FooException two
   */
  public void b() throws x.y.FooException, FooException { }
  /**
   * Text.
   * @throws x.y.FooException two
   */
  public void c() throws x.y.FooException, FooException { }
  /**
   * Text.
   * @throws x.y.FooException two
   */
  public void d() throws FooException { }
  /**
   * Text.
   * @throws FooException two
   */
  public void e() throws x.y.FooException { }
  /**
   * Text.
   * @throws FooException one
   * @throws x.y.FooException two
   */
  public void f() throws FooException, x.y.FooException { }
  /**
   * Text.
   * @throws FooException one
   * @throws FooException two
   */
  public void g() throws FooException { }
}

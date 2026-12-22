public class Foo {
    public void foo() {
        bar();
    }

    @CheckReturnValue
    private int bar() {
        return 42;
    }
}

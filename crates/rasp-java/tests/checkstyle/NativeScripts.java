package cases;

/** A class. */
public class NativeScripts {
  /** Without a space. */
  public final native void first(int a)/*-{
    this.first(a);
  }-*/;

  /** With a space. */
  public final native void second() /*-{
    this.second();
  }-*/;

  /** Behind the exceptions. */
  public final native void third() throws Exception/*-{
    this.third();
  }-*/;

  /** Inside of the parentheses. */
  public final native void fourth(int a/*-{
    this.fourth();
  }-*/);
}

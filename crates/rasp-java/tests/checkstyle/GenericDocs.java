package cases;

/** Methods with type parameters. */
public interface GenericDocs {
  /**
   * Has an annotation behind the type parameters.
   *
   * @param key a key
   * @return a value
   * @param <T> a type
   */
  <T> @Nullable T first(Class<T> key);

  /**
   * Has an annotation before the type parameters.
   *
   * @param key a key
   * @return a value
   * @param <T> a type
   */
  @Nullable <T> T second(Class<T> key);

  /**
   * Has a modifier too.
   *
   * @param key a key
   * @return a value
   * @param <T> a type
   */
  public <T> @Nullable T third(Class<T> key);
}

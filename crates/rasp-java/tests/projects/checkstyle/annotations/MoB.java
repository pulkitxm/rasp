package x;

class MoB {
  /** {@inheritDoc} */
  public @Marked String first() {
    return null;
  }

  /** {@inheritDoc} */
  @Marked
  public String second() {
    return null;
  }

  /** One. */
  public /** {@inheritDoc} */ @Marked String third() {
    return null;
  }

  /** {@inheritDoc} */
  public @Marked @Other String fourth() {
    return null;
  }

  /** {@inheritDoc} */
  private @Marked String fifth() {
    return null;
  }

  /** {@inheritDoc} */
  public String sixth() {
    return null;
  }
}

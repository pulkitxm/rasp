package x;

/** A. */
public record RecordDocs(int size) {
  /**
   * Runs it.
   *
   * @param b not there
   */
  public RecordDocs {}

  /**
   * Runs it.
   *
   * @param b not there
   */
  public static void go(int a) {}

  /** B. */
  public record Inner(int size) {
    /**
     * Runs it.
     *
     * @param b not there
     */
    public void go(int a) {}
  }

  /** C. */
  public static class Other {
    /**
     * Runs it.
     *
     * @param b not there
     */
    public void go(int a) {}

    /** D. */
    public record Deep(int size) {
      /**
       * Runs it.
       *
       * @param b not there
       */
      public void go(int a) {}
    }

    /** E. */
    private record Hidden(int size) {
      /**
       * Runs it.
       *
       * @param b not there
       */
      public void go(int a) {}
    }
  }

  /** F. */
  private static class Own {
    /** G. */
    public record Deep(int size) {
      /**
       * Runs it.
       *
       * @param b not there
       */
      public void go(int a) {}
    }
  }

  /** H. */
  public static class Last {
    void run() {
      record Local(int size) {
        /**
         * Runs it.
         *
         * @param b not there
         */
        public void go(int a) {}
      }
    }
  }
}

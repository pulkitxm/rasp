public final class MemoryWiper {
  public static void main(final String[] args) throws NoSuchFieldException, IllegalAccessException {
    for (final String s : args) {
      sun.misc.Unsafe.getUnsafe().putAddress(Long.parseLong(s), 0L); // bad
    }
  }
}

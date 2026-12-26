package a;

import java.util.ArrayList;
import java.util.List;

class AfterParameters {
  <E> @Deprecated ArrayList<E> one() {
    return null;
  }

  public <E> @Deprecated ArrayList<E>[] two() {
    return null;
  }

  public @Deprecated <E> ArrayList<E> three() {
    return null;
  }

  @Deprecated ArrayList<String> four() {
    return null;
  }

  <E> @Deprecated @SuppressWarnings("a") ArrayList<E> six(@Deprecated ArrayList<E> a, final @Deprecated ArrayList<E> b) {
    return null;
  }

  List<@Deprecated ArrayList<String>> seven() {
    return null;
  }

  <E> java.util.@Deprecated ArrayList<E> eight() {
    return null;
  }

}

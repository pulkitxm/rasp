package cases;

/** A class. */
public class SuppressTabs {
	@Deprecated
	@SuppressWarnings("all")
	public void first() {
		int a;
	}

  /** A field. */
	int second;

		@Deprecated
		@SuppressWarnings("all")
		int third;
}

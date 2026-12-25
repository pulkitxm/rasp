package demo;

/**
 * Text with <b>html</b>, a list:
 *
 * <ul>
 *   <li>one
 *   <li>two
 * </ul>
 *
 * and then more text that is long enough to be wrapped by the formatter.
 *
 * <pre>
 *   int x   = 1;
 * </pre>
 *
 * Second paragraph.
 *
 * <p>Third {@code a b} paragraph.
 *
 * <p>Fourth.
 *
 * @param a the first continued
 * @throws java.io.IOException when it fails, and then a long description that needs more than one
 *     line to print
 * @return nothing
 */
class Docs {
    /** short */
    int a;

    /** short */
    int b;

    /***/ int c;

    /***
     * three stars
     */
    int d;

    /**
     * @return the value
     */
    int e() {
        return 0;
    }

    /// A markdown *comment* with a [link][Docs] and a list:
    ///
    /// - one more
    /// - two
    ///
    /// ```
    ///   code   here
    /// ```
    ///
    /// @param x the value
    int f(int x) {
        return 0;
    }

    /**
     * {@snippet :
     *   int x   = 1;
     * }
     *
     * after
     */
    int g;
}

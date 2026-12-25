/** Dangling. */

/** Package. */
package example;

/** Import. */
import java.util.List;

/** First. */
/* between */
/** Class. */
// text
@Deprecated
/** After the annotation. */
class Javadocs {
    /** Field. */
    int a;

    /** Group. */
    int b, /** Second. */ c;

    /** Method. */
    void run(/** Parameter. */ int d) {
        /** Local. */
        int e = 1;
        /** Statement. */
        e++;
        /** Class. */
        class Local {
        }
        /** End. */
    }

    /** Initializer. */
    static {
        int f = 1;
    }

    /***/
    int g;
    /**/
    int h;
    /***/
    ;

    /** Constructor. */
    <T> Javadocs() {
    }

    enum Kind {
        /** A. */
        A,
        /** B. */
        @Deprecated B {
            /** C. */
            int c;
        }
        /** End. */
    }

    /// Markdown
    /// text
    int i;

    /// Dangling
    /// markdown

    /// Second

    /// Third
    int j;
    /// Trailing

    /**
     * Record.
     */
    record Point(/** Component. */ int x) {
        /** Compact. */
        Point {
        }
    }
    int k; /// last
    /** Last. */
}
/** After. */
/// End

package demo;

@SuppressWarnings("PMD.CommentSize")
class Sizes {
    /** Short. */
    int one;

    /**
     * A line that is far too long for the limit of eighty characters in one line of a comment.
     */
    int two;
}

class Others {
    @SuppressWarnings("PMD.CommentSize")
    void short_() {
        // short
    }

    @SuppressWarnings("PMD")
    void none() {
        /* short */
    }

    @SuppressWarnings("PMD.CommentSize")
    void tall() {
        /*
         * 1
         * 2
         * 3
         * 4
         * 5
         * 6
         * 7
         */
    }
}

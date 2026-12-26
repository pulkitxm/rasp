package a;
// first
/* block */ class Notes { // NOPMD
    int a; // trailing
    int b; /* also trailing */
    int /* inside */ c;
    int d; /* two
    lines */
    // CHECKSTYLE:OFF
    int e; // hidden
    // CHECKSTYLE:ON
    public static void main(String[] args) { }
    @SuppressWarnings("trailingcomment") static class Inner { int f; // held
        public static void main(final String... args) { }
    }
}

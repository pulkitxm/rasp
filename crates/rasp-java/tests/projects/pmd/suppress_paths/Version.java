record Version(int a) {
    static int big = 1234567;
    Version { a = 1; }
    void set(int b) { b = 1; return; }
}

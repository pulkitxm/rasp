import java.io.BufferedReader;
import java.io.IOException;

class SkippedNot {
    private static SkippedNot only;
    private int count;

    static SkippedNot get() {
        if (only == null) {
            only = new SkippedNot();
        }
        return only;
    }
}

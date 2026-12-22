package extended;

import java.util.List;

public class Extended extends Throwable {
    static class First extends Error { }

    static class Second extends AssertionError { }

    static class Third extends java.lang.Error { }

    static class Fourth extends java.lang.Throwable { }

    static class Fifth extends Exception { }

    static class Sixth extends First { }

    static class Seventh extends Unknown { }

    Error error = new Error() { };
}

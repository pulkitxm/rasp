import javax.inject.Inject;
import lombok.AccessLevel;
import lombok.AllArgsConstructor;
import lombok.NoArgsConstructor;

abstract class Declarations {
}

abstract class WithField {
    int a;
    abstract static class Nested extends WithField {
    }
    static {
        int b = 1;
    }
}

abstract class WithMethod {
    abstract void run(final int a, int b);

    native void other(final int a);

    abstract WithMethod chain(@Deprecated final String... all);
}

@AllArgsConstructor
abstract class Generated {
    int a;
}

@Deprecated
abstract class NotGenerated {
}

class Empty {
    public Empty() {
    }
}

class EmptyPackage {
    EmptyPackage() {
    }
}

public class EmptyPublic {
    public EmptyPublic() {
        super();
    }
}

class Documented {
    /** Text. */
    Documented() {
    }
}

class Commented {
    // text
    Commented() {
        // nothing
    }
}

class Injected {
    @Inject
    Injected() {
    }
}

class Throwing {
    Throwing() throws Exception {
    }
}

class Two {
    Two() {
    }

    Two(int a) {
    }

    private Two(String b) {
    }

    protected Two(long c) {
        super();
    }
}

enum Kind {
    A, B;

    Kind() {
    }

    void run() {
    }

    void commented() {
        /* text */
    }
}

record Point(int x) {
    Point {
    }

    Point() {
        this(1);
    }
}

final class Last {
    protected int a, b;
    protected static final String C = "";
    protected Last() {
    }

    protected void run() {
    }

    @Override
    protected void finalize() {
    }

    protected class Inner {
    }

    protected interface Shape {
    }

    protected enum Color {
    }

    protected record Pair() {
    }

    protected @interface Mark {
    }
}

class Utility {
    static int a;

    static void run() {
    }
}

class PrivateUtility {
    private PrivateUtility() {
    }

    static void run() {
    }
}

class PublicUtility {
    protected PublicUtility() {
    }

    static void run() {
    }
}

class MainUtility {
    static void run() {
    }

    public static void main(String[] args) {
    }
}

@NoArgsConstructor(access = AccessLevel.PRIVATE)
class LombokUtility {
    static void run() {
    }
}

@NoArgsConstructor
class LombokOpen {
    static void run() {
    }
}

class OnlyPrivate {
    private static int a;
}

class WithInstance {
    static int a;

    {
        a++;
    }
}

class OnlyEnum {
    enum One {
    }

    interface Two {
    }
}

interface Constants {
    int A = 1, B = 2;
    String C = "";

    class Nested {
    }
}

interface NotConstants {
    int A = 1;

    void run();
}

@interface AnnotationConstants {
    int A = 1;
}

class This {
    int a;

    void run() {
        This.this.a = 1;
        Runnable r = () -> This.this.a = 2;
        Runnable s = new Runnable() {
            public void run() {
                This.this.a = 3;
            }
        };
    }

    class Inner {
        void run() {
            This.this.a = 1;
            This.Inner.this.run();
            Inner.this.run();
        }
    }
}

@SuppressWarnings(value = "x")
@Deprecated(since = "1")
class Annotated {
    @SuppressWarnings(value = {"a", "b"})
    int a;

    @SuppressWarnings("a")
    int b;

    @Deprecated(since = "", forRemoval = false)
    int c;

    volatile int d, e;
    private static volatile Object f = null;

    void multi() {
        int a, b;
        int c = 1, d = 2,
            e = 3;
        int f = 1,
            g = 2;
        for (int i = 0, j = 0; i < 1; i++) {
            j++;
        }
        switch (a) {
            case 1:
                int h, i;
        }
    }
}

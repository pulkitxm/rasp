package typed;

import java.util.Comparator;
import java.util.List;
import java.util.function.Supplier;
import junit.framework.TestCase;
import org.junit.Test;
import org.junit.jupiter.api.Nested;

public class Typed {
    int number;
    double real;
    long wide;
    Integer boxed;
    String text;
    boolean flag;
    Boolean box;
    Unknown unknown;

    void sums(List<String> names) {
        Object[] all = {
            (number + 1) + text, text + (number + 1), (number + 1) + number, number + (number + 1),
            number + (real + 1), real + (number + 1), (text + 1) + number, text + (text + 1), number + (boxed + 1),
            boxed + (boxed + 1), number + (number - 1), number - (number + 1), text + (number - 1), text + (names.size() + 1),
            (names.size() + 1) + names.get(0), (unknown.size() + 1) + text, unknown.size() + (number + 1),
            number + (unknown.size() + 1), (wide + number) + wide, wide + (number + 'a'), (names.get(0) + 1) + text,
            ('a' + number) + text, number + ((float) 1 + 1), unknown + (text + 1), (unknown + text) + 1,
        };
        sums(null);
    }

    boolean plain() {
        if (flag) {
            return flag;
        }
        return false;
    }

    boolean called(List<String> names) {
        if (names.isEmpty()) {
            return names.contains("a");
        } else {
            return false;
        }
    }

    boolean unboxed() {
        if (flag) {
            return box;
        }
        return true;
    }

    boolean unknown() {
        if (flag) {
            return unknown.is();
        }
        return true;
    }

    Boolean boxedResult() {
        if (flag) {
            return Boolean.TRUE;
        }
        return false;
    }

    static final class Closed extends Base<String> implements Comparator<String> {
        protected void open() {
            run();
        }

        protected void typed(String value) {
            run();
        }

        protected void typed(Integer value) {
            run();
        }

        protected Object clone() {
            return null;
        }

        protected void run() {
            open();
        }

        public int compare(String One, String two) {
            return 0;
        }

        protected void Loud() {
            run();
        }
    }

    static class Base<T> {
        protected void open() {
            number();
        }

        protected void typed(T value) {
            number();
        }

        protected void Loud() {
            number();
        }

        private void number() {
            open();
        }
    }

    static final class Far extends Unknown {
        protected void open() {
            toString();
        }

        protected void finalize() {
            toString();
        }
    }

    static class case_plain {
        int number;
    }

    static class case_static {
        @Test
        public void runs() {
            toString();
        }
    }

    class case_inner {
        @Test
        public void runs() {
            toString();
        }
    }
}

class tests_inherited extends tests_base {
    int number;
}

class tests_again extends tests_inherited {
    int number;
}

abstract class tests_base {
    @Test
    public void runs() {
        toString();
    }
}

class Runs_nested {
    @Nested
    class Inside {
        int number;
    }
}

class Runs_interface implements Runs_contract {
    int number;
}

interface Runs_contract {
    @org.junit.jupiter.api.Test
    default void Runs() {
        toString();
    }
}

class cases_old extends TestCase {
    public void test_name() {
        toString();
    }

    public void testName() {
        toString();
    }
}

class cases_older extends cases_old {
    public void test_other() {
        toString();
    }

    void test_hidden() {
        toString();
    }
}

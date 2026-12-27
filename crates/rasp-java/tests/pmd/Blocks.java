package example;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;

class Blocks {
    int a;

    {
        a = 1;
    }

    static {
        System.out.println();
    }

    Object one = new ArrayList<String>() {{
        add("");
    }};

    Object two = new ArrayList<String>() {
        {
            add("");
        }
        int b;
    };

    Object three = new ArrayList<String>() {
        static {
        }
    };

    enum Kind {
        A {
            {
                run();
            }
        };

        {
            run();
        }

        void run() {
            ;
        }
    }

    int catches(Object o) {
        try {
            a++;
        } catch (RuntimeException e) {
        } catch (Exception ignored) {
        } catch (Error expected) {
        } catch (Throwable ignoredToo) {
            // comment
        }
        try {
            a++;
        } catch (RuntimeException e) {
            if (e instanceof IllegalStateException) {
                a++;
            }
            if (e instanceof IllegalStateException f && f.getCause() instanceof Error) {
                a++;
            }
            if (o instanceof String) {
                a++;
            }
            if (e instanceof java.lang.IllegalArgumentException) {
                a++;
            }
            if ((e) instanceof final IllegalStateException g) {
                a++;
            }
            try {
                a++;
            } catch (Exception h) {
                if (e instanceof IllegalStateException || h instanceof IllegalStateException) {
                    a++;
                }
            }
        } finally {
            a++;
            if (a > 1) {
                return 1;
            }
            Runnable r = () -> {
                a++;
                return;
            };
            java.util.function.Supplier<Integer> s = new java.util.function.Supplier<>() {
                public Integer get() {
                    return 1;
                }
            };
        }
        return 0;
    }

    void labels(int a) {
        one:
        for (;;) {
            break;
        }
        two:
        for (;;) {
            if (a > 1) {
                break two;
            }
            three:
            for (;;) {
                if (a > 2) {
                    continue two;
                }
            }
        }
    }

    void switches(int a, Object o) {
        switch (a) {
            default:
                a++;
                break;
            case 1:
                a--;
        }
        switch (a) {
            case 1:
            default:
        }
        int b = switch (a) {
            default -> 1;
            case 2 -> 2;
        };
        switch (o) {
            case null, default -> a++;
            case String s when s.isEmpty() -> a--;
        }
        switch (a) {
            case 1:
                defalt:
                a++;
                for (;;) {
                    other:
                    a++;
                }
            case 2:
                Runnable r = () -> {
                    third:
                    a.run();
                };
        }
    }
}

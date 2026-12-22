package example;

class Returns {
    Returns() {
        return;
    }

    void plain() {
        return;
    }

    void nested(int a, boolean b) {
        if (b) {
            a++;
            return;
        } else if (a > 1) {
            return;
        }
        if (b) {
            return;
        } else {
            a++;
            return;
        }
    }

    void loops(int a, boolean b) {
        while (b) {
            a++;
            return;
        }
        do {
            return;
        } while (b);
    }

    void lastLoop(boolean b) {
        for (;;) {
            return;
        }
    }

    void tries(boolean b) {
        try {
            b = !b;
            return;
        } catch (IllegalStateException e) {
            b = true;
            return;
        } finally {
            b = false;
        }
    }

    void switches(int a) {
        switch (a) {
            case 1:
                a++;
                return;
            case 2: {
                a++;
                return;
            }
            default:
                a--;
                return;
        }
    }

    void arrows(int a) {
        switch (a) {
            case 1 -> {
                a++;
                return;
            }
            default -> {
                return;
            }
        }
    }

    void lambda() {
        Runnable r = () -> {
            return;
        };
        Runnable s = () -> {
            if (r != null) {
                return;
            }
            r.run();
        };
        synchronized (this) {
            return;
        }
    }

    void local() {
        label:
        {
            return;
        }
    }

    void before() {
        class Local {
            void inner() {
                return;
            }
        }
        return;
    }

    void after(boolean b) {
        if (b) {
            return;
        }
        class Local {
        }
    }
}

package demo;

class Statements {
    int run(Object value, int number) throws Exception {
        if (number > 0) return 1;
        else if (number < 0) {
            return -1;
        } else {
            number++;
        }
        for (int i = 0, j = 1; i < 10; i++, j--) {
            continue;
        }
        for (; ; ) {
            break;
        }
        for (String item : items) System.out.println(item);
        outer:
        while (true) {
            while (false)
                ;
            break outer;
        }
        do {
            number--;
        } while (number > 0);
        switch (number) {
            case 1:
            case 2:
                run();
                break;
            case 3:
                {
                    run();
                }
            default:
        }
        switch (number) {
            case 1, 2 -> run();
            case 3 -> {
                run();
            }
            default -> throw new Exception();
        }
        int result =
                switch (value) {
                    case Integer i when i > 10 -> i;
                    case Point(int x, var y) -> {
                        yield x;
                    }
                    case null, default -> 0;
                };
        try {
            run();
        } catch (IllegalStateException | IllegalArgumentException e) {
        } finally {
            close();
        }
        try (var in = open();
                Reader reader = new Reader(in); ) {
            run();
        } catch (final Exception e) {
            throw e;
        }
        try (in) {}
        synchronized (this) {
            run();
        }
        assert number > 0 : "a message";
        final var local = 1;
        class Local {}
        if (value instanceof String text && !text.isEmpty()) {}
        @SuppressWarnings("unchecked")
        List<String> list = (List<String>) value;
        {
            int nested = 0;
        }
        // a comment that is longer than one hundred columns and because of this it must be wrapped
        // on to a second line
        // no space
        /* block */ run(); /* after */ // end
        /*
         * starred
         * uneven
         */
        run();
        //noinspection unused
        run(); //$NON-NLS-1$

        /// markdown looking comment
        /// in a method
        return result;
        // last
    }
    // end of class
}
// end of file

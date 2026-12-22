package demo;

import java.util.List;
import java.util.stream.Collectors;

class Expressions {
    void calls(List<String> items) {
        items.stream()
                .filter(item -> item.length() > 3)
                .map(String::trim)
                .collect(Collectors.toList())
                .forEach(System.out::println);
        ImmutableList.builder().add(1).add(2).build();
        ImmutableMap<String, Integer> map =
                ImmutableMap.<String, Integer>builder()
                        .put("one", 1)
                        .put("two", 2)
                        .put("three", 3)
                        .build();
        com.example.deeply.nested.packages.SomeClass.someStaticMethod(
                firstArgument, secondArgument, thirdArgument, fourth);
        this.fieldNumberOne
                .fieldNumberTwo
                .fieldNumberThree
                .methodNumberOne()
                .methodNumberTwo()
                .methodNumberThree();
        String.format(
                "A long format string with %s and %s and more words in it",
                firstArgumentOfFormat, secondArgument, third);
        logger.atInfo().withCause(theException).log(
                "message with %s and a lot more text than usual", argumentNumberOne);
        execute(() -> {
            run();
        });
        execute(
                name,
                (a, b) -> a + b,
                (int x, final String y) -> {
                    return x;
                });
        executor.submit(() -> {
            throw new IllegalStateException("a message that is quite long for one line");
        });
        consume(
                item -> item,
                item -> {
                    return item;
                });
        int total =
                first
                        + second * third
                        - (fourth / fifth) % sixth
                        + seventhOperandWithLongName
                        + eighthOperandWithLongName
                        + ninth;
        boolean all =
                conditionNumberOne && conditionNumberTwo
                        || conditionNumberThree && !conditionNumberFour
                        || conditionFive;
        int unary = - -a + +b - --c + ++d + ~e + -1;
        x += 1;
        x >>>= 2;
        x <<= 3;
        y = z = 1;
        Object o =
                condition
                        ? "a value that is long enough to break the line"
                        : otherCondition ? "another long value" : "the last";
        Object array = new int[] {1, 2, 3}[0];
        int[][] grid = new int[10][];
        Object cast = (List<String>) (Object) items;
        Object intersect = (Runnable & java.io.Serializable) () -> {};
        outer.new Inner(1);
        new Thread() {
            @Override
            public void run() {}
        }.start();
        Supplier<int[]> maker = int[]::new;
        Supplier<List<String>> other = ArrayList<String>::new;
        char c = '\'';
        long l = 0XFFL;
        double d = 1.e3 + .5f + 0x1.8p1;
        int under = 1_000_000;
        String joined =
                "this is a very long string literal that goes far past the limit of one hundred"
                        + " columns and must be split into parts"
                        + items
                        + " tail";
        call(
                "another long string with an escape\n"
                        + "in the middle of the text, and then many more words after it to pass the"
                        + " limit",
                1);
        String block =
                """
                first line
                  second \
                line
                last\
                """;
        String placed =
                text(
                        """
                        <html>
                        </html>
                        """);
        veryLongMethodNameNumberOne(argumentNumberOne, argumentNumberTwo)
                .veryLongMethodNameNumberTwo(argumentNumberThree);
        foo(/* first= */ 1, /* second= */ 2, 3 /* third */);
        foo( // why
                1, 2);
        values[index[0]][1] = new String[] {"a"};
    }
}

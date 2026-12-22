public class Something {
    public void foo() {
        List.of("foo").size(); // result unused
        Stream.of("bar").map(item -> System.out.format("%s", item)); // result unused
        Stream.of("bar").forEach(item -> System.out.format("%s", item)); // better
    }
}

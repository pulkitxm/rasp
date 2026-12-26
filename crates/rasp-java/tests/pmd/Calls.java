package calls;

import com.google.common.collect.ImmutableList;
import com.google.common.collect.Lists;
import java.io.InputStream;
import java.math.BigDecimal;
import java.math.BigInteger;
import java.math.MathContext;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Map;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.stream.Stream;

public class Calls extends Thread {
    private static final String ONE = "1";
    private static final int TEN = 10;

    enum Color { RED, GREEN, BLUE }

    sealed interface Shape permits Circle, Square { }

    record Circle(int radius) implements Shape { }

    record Square(int side) implements Shape { }

    void switches(Color color, int number, TimeUnit unit, String text, Unknown unknown, Shape shape, boolean flag) {
        switch (color) {
            case RED:
            case GREEN:
                break;
        }
        switch (color) {
            case RED, GREEN, BLUE -> number++;
        }
        switch (color) {
            case RED, GREEN -> number++;
        }
        switch (color) {
            case RED -> number++;
            case null, default -> number--;
        }
        switch (number) {
        }
        switch (number) {
            case 1:
                break;
        }
        switch (number) {
            case 1:
                break;
            default:
        }
        switch (unit) {
            case NANOSECONDS, MICROSECONDS, MILLISECONDS, SECONDS, MINUTES, HOURS, DAYS:
                break;
        }
        switch (unit) {
            case NANOSECONDS, MICROSECONDS, MILLISECONDS, SECONDS, MINUTES, HOURS:
                break;
        }
        switch (text) {
            case "a" -> number++;
        }
        switch (unknown) {
            case A -> number++;
        }
        switch (shape) {
            case Circle circle -> number++;
            case Square(int side) -> number--;
        }
        switch ((color)) {
            case RED:
            case GREEN:
            case BLUE:
                switch (number) { case 1: break; }
        }
    }

    void arrays(List<String> names, Collection<Object> all, ArrayList<String> own, int size, Unknown other) {
        names.toArray(new String[0]);
        names.toArray(new String[names.size()]);
        names.toArray(new String[size]);
        names.toArray((new String[1]));
        names.toArray(new String[0x0]);
        names.toArray(new String[] {});
        names.toArray(String[]::new);
        all.toArray(new Object[size][0]);
        own.toArray(new String[own.size()]);
        other.toArray(new String[size]);
        this.toArray(new String[size]);
        String[] kept = (names).toArray(new String[size - 1]);
    }

    <T> T[] toArray(T[] into) {
        return into;
    }

    void numbers(String text) {
        Object[] all = {
            new BigInteger("0"), new BigInteger("1"), new BigInteger("2"), new BigInteger("10"),
            new BigInteger("3"), new BigInteger(ONE), new BigInteger(text), new BigInteger("1", 10),
            new BigDecimal(0), new BigDecimal(1L), new BigDecimal(1.0), new BigDecimal("0."), new BigDecimal("0.0"),
            new BigDecimal("2"), new BigDecimal(TEN), new BigDecimal(5 + 5), new BigDecimal("10", MathContext.UNLIMITED),
            new java.math.BigDecimal("10"), new BigDecimal('1'), new BigInteger("1" + "0"),
            new BigDecimal(BigInteger.ONE), new BigDecimal(("1")) { },
        };
        numbers(String.valueOf(all));
    }

    void results(List<String> names, Map<String, String> map, InputStream in, AtomicInteger count, Unknown unknown) throws Exception {
        names.size();
        names.get(0);
        names.contains("a");
        names.add("a");
        names.iterator();
        names.stream().map(String::trim);
        names.stream().forEach(System.out::println);
        map.get("a");
        map.getClass();
        "a".trim();
        ONE.length();
        String.valueOf(1);
        String.format("%s", "a");
        in.skip(1);
        in.read();
        in.read(new byte[1]);
        in.read(new byte[1], 0, 1);
        in.available();
        count.getAndIncrement();
        count.get();
        count.incrementAndGet();
        BigInteger.ONE.add(BigInteger.TEN);
        BigDecimal.valueOf(1);
        Stream.of(1);
        toString();
        this.hashCode();
        super.equals(names);
        unknown.toString();
        unknown.getName();
        unknown.hashCode();
        new Object().equals(unknown);
        getName();
        isAlive();
        java.time.Duration.ofDays(1);
        java.time.LocalDate.now().plusDays(1);
        java.net.URI.create("a").getHost();
        ImmutableList.of(1);
        Lists.newArrayList();
        Lists.reverse(names);
        ImmutableList.builder().add(1);
        ImmutableList.builder().build();
        checked();
        ignored();
        nothing();
        new Checked().first();
        new Checked().second();
        new int[1].clone();
        Color.valueOf("RED");
        Color.RED.compareTo(Color.BLUE);
        Color.RED.name();
        int size = names.size();
        Runnable run = () -> names.size();
        Runnable block = () -> { names.size(); };
        for (names.size(); size < 1; names.size()) {
            size++;
        }
        switch (size) {
            case 1 -> names.size();
            default -> names.isEmpty();
        }
    }

    @CheckReturnValue
    int checked() {
        return 1;
    }

    @CanIgnoreReturnValue
    int ignored() {
        return 1;
    }

    @CheckReturnValue
    void nothing() {
        checked();
    }

    @javax.annotation.CheckReturnValue
    static class Checked {
        int first() {
            return 1;
        }

        @com.google.errorprone.annotations.CanIgnoreReturnValue
        int second() {
            return 1;
        }
    }

    void threads(Thread thread, Calls own, Runnable task, Unknown unknown) {
        thread.run();
        own.run();
        task.run();
        unknown.run();
        run();
        this.run();
        super.run();
        new Thread().run();
        new Thread(() -> { }).start();
        Thread.currentThread().run();
        ThreadGroup group = new ThreadGroup("a");
        group = thread.getThreadGroup();
        group = getThreadGroup();
        unknown.getThreadGroup(1, 2);
        new Own("b");
        new ThreadGroup(group, "c") { };
    }

    static class Own extends ThreadGroup {
        Own(String name) {
            super(name);
        }
    }
}

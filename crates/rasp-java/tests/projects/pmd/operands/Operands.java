import java.io.BufferedReader;
import java.io.IOException;

class Operands {
    private static Operands only;
    private int count;

    static Operands get() {
        if (only == null) {
            only = new Operands();
        }
        return only;
    }

    int read(BufferedReader in) throws IOException {
        String line;
        int total = 0;
        while ((line = in.readLine()) != null) {
            total += count++;
        }
        if ((line = in.readLine()) == null) {
            total = count = 2;
        }
        for (int i = 0; (i = i + 1) < 3; i += 1) {
            total--;
        }
        do {
            total += --count;
        } while ((count -= 1) > 0);
        switch (count = 3) {
            case 1 -> total = 4;
            default -> total++;
        }
        return total = 5;
    }

    void run(Runnable first) {
        try {
            first.run();
        } catch (NullPointerException error) {
            count = 1;
        } catch (IllegalStateException | IllegalArgumentException error) {
            count = 2;
        } catch (RuntimeException error) {
            count = 3;
        } catch (Exception error) { // NOPMD
            count = 4;
        }
        try {
            first.run();
        } catch (Exception error) {
            count = 5;
        }
    }

    @SuppressWarnings("PMD.AssignmentInOperand")
    int quiet() {
        return count = 6;
    }
}

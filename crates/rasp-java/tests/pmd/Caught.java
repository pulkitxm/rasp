package caught;

import java.util.Map;
import java.util.concurrent.TimeoutException;
import org.missing.Policy;

public class Caught {
    static class Own extends Exception {
        @Override
        public String getMessage() {
            return "";
        }

        public void log(String text) {
        }
    }

    static class Other extends Exception {
        @Override
        public String getMessage() {
            return "";
        }

        public void log(String text) {
        }
    }

    void qualified() {
        try {
            run();
        } catch (Exception e) {
            boolean a = e instanceof java.io.IOException;
            boolean b = e instanceof org.missing.Failure;
            boolean c = e instanceof Policy.Failure;
            boolean d = e instanceof Caught.Own;
            boolean f = e instanceof Unknown.Failure;
            boolean g = e instanceof caught.Caught.Own;
            boolean h = e instanceof Map.Entry<?, ?>;
            boolean i = e instanceof org.missing.Failure.Nested;
        }
    }

    void messages() {
        try {
            run();
        } catch (Own e) {
            print(e.getMessage());
        } catch (Other e) {
            print(e.getMessage());
        } catch (TimeoutException e) {
            print(e.getMessage());
        }
    }

    void logs() {
        try {
            run();
        } catch (Own e) {
            e.log("a");
        } catch (Other e) {
            e.log("a");
        }
    }

    void traces() {
        try {
            run();
        } catch (Own e) {
            e.printStackTrace();
        } catch (Other e) {
            e.printStackTrace();
        }
    }

    void missing() {
        try {
            run();
        } catch (Policy.Failure e) {
            print(e.getMessage());
        } catch (Own e) {
            print(e.getMessage());
        } catch (org.missing.Failure e) {
            print(e.getMessage());
        }
    }

    void rethrown() {
        try {
            run();
        } catch (Policy.Failure e) {
            throw new IllegalStateException(e);
        } catch (Own e) {
            throw new IllegalStateException(e);
        } catch (org.missing.Failure e) {
            throw new IllegalStateException(e);
        }
    }

    void printed() {
        try {
            run();
        } catch (IllegalStateException e) {
            System.out.println(e);
        } catch (Own e) {
            System.out.println(e);
        } catch (Policy.Failure e) {
            System.out.println(e);
        }
    }

    void print(String text) {
        run();
    }

    void run() {
        print("");
    }
}

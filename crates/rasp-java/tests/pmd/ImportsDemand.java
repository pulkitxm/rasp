import java.util.*;
import java.util.concurrent.*;
import java.util.function.*;
import java.io.*;
import java.net.*;
import java.nio.*;
import java.nio.file.*;
import java.time.*;
import static java.lang.Math.*;
import static java.util.Map.*;
import static java.util.AbstractMap.*;
import static java.util.concurrent.TimeUnit.*;
import static java.io.ObjectStreamConstants.*;
import static javax.swing.SwingConstants.*;

/**
 * {@link Files#walk(Path, Function)} {@link Entry}
 */
class ImportsDemand {
    ConcurrentMap<String, Supplier> map;
    SimpleEntry<String, String> entry;
    int top = TOP;
    double d = PI + sin(1);

    void a() throws IOException {
        switch (get()) {
            case DAYS -> run();
            default -> { }
        }
        Object o = LocalDate::of;
    }

    TimeUnit get() {
        return null;
    }

    void run() {
    }
}

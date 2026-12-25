package formats;

import java.text.DateFormat;
import java.text.DecimalFormat;
import java.text.Format;
import java.text.SimpleDateFormat;
import java.util.Date;
import org.apache.commons.lang3.time.FastDateFormat;

public class Formats {
    private static final SimpleDateFormat DATE = new SimpleDateFormat("yyyy");
    private static final DateFormat FIRST = DateFormat.getInstance(), SECOND = DateFormat.getInstance();
    private static final FastDateFormat FAST = FastDateFormat.getInstance();
    private static final DecimalFormat[] MANY = {};
    private static final Object LOCK = new Object();
    private final Format own = new SimpleDateFormat();
    static Format shared;

    static {
        DATE.setLenient(false);
        Runnable run = () -> DATE.setLenient(true);
    }

    {
        DATE.setLenient(false);
    }

    void use(Date date) {
        DATE.format(date);
        (DATE).format(date);
        Formats.DATE.format(date);
        this.DATE.format(date);
        FIRST.format(date);
        SECOND.format(date);
        FAST.format(date);
        MANY[0].format(1);
        own.format(date);
        Runnable run = () -> shared.format(date);
        print(DATE);
        DATE.clone().toString();
        shared = null;
        synchronized (DATE) {
            DATE.format(date);
            Formats.DATE.format(date);
            FIRST.format(date);
        }
        synchronized (Formats.DATE) {
            DATE.format(date);
        }
        synchronized (LOCK) {
            DATE.format(date);
        }
        synchronized (DATE) {
            synchronized (LOCK) {
                DATE.format(date);
            }
        }
        DateFormat DATE = null;
        DATE.format(date);
    }

    synchronized static void locked(Date date) {
        DATE.format(date);
    }

    void print(Object object) {
        use(null);
    }

    interface Held {
        Format HELD = new SimpleDateFormat();

        default String text() {
            return HELD.format(null);
        }
    }
}

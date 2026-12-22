package a.b;

import a.b.Same;
import a.b.*;
import java.lang.String;
import java.lang.*;
import java.lang.reflect.*;
import java.util.List;
import java.util.List;
import java.util.*;
import java.util.*;
import java.util.Map.Entry;
import java.util.Map.*;
import java.util.function.Function;
import java.util.function.*;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.*;
import java.io.IOException;
import java.io.Reader;
import java.io.Writer;
import java.io.File;
import java.io.FileFilter;
import java.io.Serializable;
import java.nio.file.*;
import java.nio.charset.*;
import java.net.URI;
import java.net.URL;
import java.math.BigDecimal;
import java.math.BigInteger;
import java.text.*;
import java.time.Duration;
import java.time.Instant;
import java.time.Month;
import static java.lang.Math.max;
import static java.lang.Math.max;
import static java.lang.Math.min;
import static java.lang.Math.*;
import static java.util.Collections.emptyList;
import static java.util.Collections.*;
import static java.util.Map.Entry.*;
import static java.util.concurrent.TimeUnit.SECONDS;
import static java.util.concurrent.TimeUnit.*;
import static java.time.Month.MAY;
import static java.time.Month.JUNE;
import static java.lang.Character.UnicodeBlock;
import static java.lang.Integer.MAX_VALUE;
import static java.nio.charset.StandardCharsets.*;
import static a.b.Imports.Inner;
import static a.b.Imports.own;
import static a.b.Same.thing;
import static org.unknown.Asserts.assertThat;
import static org.unknown.Asserts.unusedOne;
import static org.unknown.More.*;
import org.unknown.Gone;
import org.unknown.GoneToo;
import org.unknown.all.*;

/**
 * Uses {@link Reader} and {@linkplain Writer#write(char[], int, int) text}.
 *
 * @see URI
 * @see URL#equals(BigDecimal, BigInteger...)
 * @throws IOException never
 * @exception FileFilter never
 */
class Imports {
    static class Inner {
    }

    static int own;
    List<String> list = emptyList();
    Entry<String, Function<String, String>> entry;
    int most = max(1, MAX_VALUE);
    Object gone = Gone.make();
    Object charset = UTF_8;
    TimeUnit unit = SECONDS;
    Object checked = assertThat(1);

    int month(Month month) {
        switch (month) {
            case MAY:
                return 1;
            default:
                return own;
        }
    }

    /** {@value Serializable#x} {@snippet : // @link substring="x" target="Duration#ofDays" } */
    void a() {
        Inner inner = new Inner();
    }

    /// See [Instant] and [File#exists()] and [text][Paths].
    void b() throws ParseException {
        abs(1);
    }
}

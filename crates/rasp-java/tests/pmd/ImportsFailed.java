import com.acme.*;
import com.acme.Thing;
import com.acme.Other;
import com.acme.Third;
import static com.acme.Tools.*;
import static com.acme.Tools.make;
import static com.acme.Tools.CONSTANT;
import static com.acme.Tools.third;
import static java.util.Collections.*;
import static java.util.Collections.sort;
import java.util.*;
import java.util.ArrayList;

class ImportsFailed extends Thing {
    void a() {
        make(1);
        int b = CONSTANT;
        Other.call();
        third.value.length();
        Third.Inner x;
        sort();
        sort(1, 2, 3);
        nothing();
        String s = NOTHING;
    }

    /**
     * {@link ArrayList}, {@link  com.acme.Third Third}
     * {@link #a()} {@link #b(ArrayList)}
     * @see "Quoted"
     * @see <a href="x">y</a>
     */
    void b() {
    }
}

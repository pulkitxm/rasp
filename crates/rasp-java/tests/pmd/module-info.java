import java.util.List;
import java.util.Map;
import java.util.function.*;
import java.util.Set;
import java.util.Map;

/** {@link Set} */
@Deprecated
module a.b {
    requires java.base;
    uses List;
    uses java.util.List;
    uses java.lang.Runnable;
    exports a.b.c;
    provides java.util.function.Function with a.b.Impl, java.util.ArrayList;
    provides Supplier with a.b.Impl;
}

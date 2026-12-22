/** A module. */
@Deprecated
open module demo.sample {
    requires java.base;
    requires transitive java.sql;
    requires static java.xml;

    exports demo.api;
    exports demo.internal to
            demo.one,
            demo.two;

    opens demo.api;

    uses demo.api.Service;

    provides demo.api.Service with
            demo.internal.First,
            demo.internal.Second;
}

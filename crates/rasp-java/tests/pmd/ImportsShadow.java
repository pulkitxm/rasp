package a.b;

import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.Collection;
import java.util.function.Supplier;
import java.sql.Date;
import java.sql.*;
import java.util.*;
import java.awt.Point;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.Object;
import java.lang.Runtime.Version;
import java.lang.Integer;
import java.lang.Override;
import static java.util.Objects.hash;
import static java.util.Objects.equals;
import static java.util.Objects.requireNonNull;
import static java.util.Arrays.asList;
import static java.util.Arrays.*;
import static java.lang.System.out;
import static java.lang.System.err;
import static java.lang.System.*;
import static java.util.stream.Collectors.toList;
import static java.util.stream.Collectors.*;

@Retention(RetentionPolicy.CLASS)
@interface ImportsShadow {
    class Set {
    }

    class A<Map> {
        Map map;
        Set set;
        List list;
        java.util.Collection<Date> coll;

        int hash() {
            return hash();
        }

        boolean same() {
            return equals(null, null);
        }

        void print(String err, Object point) {
            out.println(err);
            Supplier<Object> s = Point::new;
            asList(1, 2).stream().collect(toList());
            fill(new int[1], 1);
            Object Point = null;
            Point.hashCode();
            identityHashCode(null);
            Integer.parseInt("1");
            Version version;
        }

        @Override
        public String toString() {
            return super.toString();
        }
    }
}

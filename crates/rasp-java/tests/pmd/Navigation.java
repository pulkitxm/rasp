package t;

import java.sql.*;

class Navigation {
  ResultSet rs;
  boolean field = rs.next();
  boolean unused = (rs.last());
  Object holder = new Object() { boolean inner = rs.next(); { rs.next(); } };
  static { rs.next(); }
  { boolean b = rs.next(); if (b) { } }

  boolean m(ResultSet rs, Statement st, MyResults mine, missing.Results other) throws SQLException {
    rs.next();
    rs.previous();
    rs.first();
    rs.last();
    rs.beforeFirst();
    rs.getInt(1);
    this.rs.next();
    st.executeQuery("x").next();
    mine.next();
    mine.first();
    other.next();
    next();
    if (rs.next()) { rs.next(); }
    if (!rs.next()) { } else { rs.next(); }
    if (true) { rs.next(); } else rs.last();
    while (rs.next()) { rs.next(); }
    while (true) { rs.next(); }
    do { rs.next(); } while (rs.next());
    for (; rs.next(); rs.next()) { rs.next(); }
    boolean a = rs.next();
    boolean b = rs.next();
    if (b) { }
    boolean c = rs.next();
    c = false;
    boolean d = rs.next();
    d |= true;
    boolean e = rs.next();
    foo(e = true);
    while (b) { rs.next(); }
    while (b && true) { rs.next(); }
    while (field) { rs.next(); }
    while (a == true) { rs.first(); }
    boolean f;
    f = rs.next();
    if (f) { }
    boolean g = !rs.next() && b;
    foo(rs.next());
    foo(rs.next() ? 1 : 2);
    foo((rs.next()) ? 1 : 2);
    foo(!rs.next() ? rs.next() : 2);
    int h = rs.next() ? 1 : 2;
    int k = true ? (rs.next() ? 1 : 2) : 3;
    switch (rs.next() ? 1 : 2) { default: rs.next(); }
    Runnable r = () -> rs.next();
    Runnable q = () -> { boolean z = rs.next(); foo(z); };
    boolean y = foo(() -> rs.next());
    foo(y);
    while (foo(() -> rs.next())) { rs.next(); }
    while (new Object() { boolean v = rs.next(); } != null) { rs.next(); }
    foo(new Object() { boolean v = rs.next(); boolean w() { return v; } });
    assert rs.next();
    Runnable s = rs::next;
    try (ResultSet t = open(rs.next())) { foo(t); }
    try (ResultSet t = open(rs.next())) { }
    for (boolean t = rs.next(); t; t = rs.next()) { }
    for (Object o : list(rs.next())) { foo(o); }
    boolean u = rs.next(), v = u;
    if (v) return rs.next();
    synchronized (this) { rs.next(); }
    if (foo(() -> { rs.next(); })) { rs.next(); }
    throw new SQLException("" + rs.next());
  }
  enum E { A(rs.next()); E(boolean b) { } }
  abstract static class MyResults implements ResultSet { public boolean first() { return next(); } }
  boolean next() { return true; }
  boolean x() { return foo(() -> { rs.next(); }); }
}

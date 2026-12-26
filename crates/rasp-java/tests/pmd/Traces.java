package p;

import java.io.IOException;
import java.lang.reflect.InvocationTargetException;

class Traces {
    Exception field;

    void a() throws Exception {
        try { b(); } catch (IOException e) { throw new RuntimeException(); }
        try { b(); } catch (IOException e) { throw new RuntimeException(e); }
        try { b(); } catch (IOException e) { throw new RuntimeException(e.getMessage()); }
        try { b(); } catch (IOException e) { throw new RuntimeException("a", e); }
        try { b(); } catch (IOException e) { throw new RuntimeException("a" + e); }
        try { b(); } catch (IOException e) { throw new RuntimeException(e.toString()); }
        try { b(); } catch (IOException e) { throw e; }
        try { b(); } catch (IOException e) { throw (RuntimeException) e.getCause(); }
        try { b(); } catch (IOException e) { throw new RuntimeException(e.getCause()); }
        try { b(); } catch (InvocationTargetException e) { throw new RuntimeException(e.getTargetException()); }
        try { b(); } catch (InvocationTargetException e) { throw e.getTargetException(); }
        try { b(); } catch (InvocationTargetException e) { throw e.getCause(); }
        try { b(); } catch (IOException e) { RuntimeException x = new RuntimeException(); throw x; }
        try { b(); } catch (IOException e) { RuntimeException x = new RuntimeException(); x.initCause(e); throw x; }
        try { b(); } catch (IOException e) { RuntimeException x = new RuntimeException(e); throw x; }
        try { b(); } catch (IOException e) { RuntimeException x; x = new RuntimeException(e); throw x; }
        try { b(); } catch (IOException e) { RuntimeException x = null; x = new RuntimeException(); throw x; }
        try { b(); } catch (IOException e) { throw (IOException) new IOException().initCause(e); }
        try { b(); } catch (IOException e) { throw (IOException) new IOException().fillInStackTrace(); }
        try { b(); } catch (IOException e) { throw new RuntimeException(e.getMessage(), e); }
        try { b(); } catch (IOException e) { throw make(e); }
        try { b(); } catch (IOException e) { throw make(); }
        try { b(); } catch (IOException e) { throw make(e.getMessage()); }
        try { b(); } catch (IOException e) { throw field; }
        try { b(); } catch (IOException e) { throw this.field; }
        try { b(); } catch (IOException e) { throw e == null ? new RuntimeException() : e; }
        try { b(); } catch (IOException e) { throw new RuntimeException(e == null ? null : e); }
        try { b(); } catch (IOException e) { if (e != null) { throw new RuntimeException(); } }
        try { b(); } catch (IOException e) { try { b(); } catch (IOException f) { throw new RuntimeException(e); } }
        try { b(); } catch (IOException e) { try { b(); } catch (IOException f) { throw new RuntimeException(f); } }
        try { b(); } catch (IOException e) { Runnable r = () -> { throw new RuntimeException(); }; }
        try { b(); } catch (IOException e) { new Object() { void c() { throw new RuntimeException(); } }; }
        try { b(); } catch (IOException e) { throw new RuntimeException(); } catch (RuntimeException | Error e) { throw new IOException(); }
        try { b(); } catch (IOException e) { throw new RuntimeException(new Error(e)); }
        try { b(); } catch (IOException e) { throw new RuntimeException((Throwable) e); }
        try { b(); } catch (IOException e) { throw new RuntimeException((e)); }
        try { b(); } catch (IOException e) { e = new IOException(); throw e; }
        try { b(); } catch (IOException e) { Exception f = e; throw new RuntimeException(f); }
        try { b(); } catch (IOException e) { Exception f = e; throw f; }
        try { b(); } catch (IOException e) { RuntimeException x = new RuntimeException(); x.addSuppressed(e); throw x; }
        try { b(); } catch (IOException e) { RuntimeException x = new RuntimeException(); x.setStackTrace(e.getStackTrace()); throw x; }
        try { b(); } catch (IOException ignored) { throw new RuntimeException(); }
        try { b(); } catch (IOException expected) { throw new RuntimeException(); }
        try { b(); } catch (IOException _) { throw new RuntimeException(); }
        try { b(); } catch (IOException e) { throw new RuntimeException() { { initCause(e); } }; }
        try { b(); } catch (IOException e) { throw new Unknown("a"); }
        try { b(); } catch (IOException e) { throw Unknown.make("a"); }
        try { b(); } catch (IOException e) { throw Unknown.make(e); }
        try { b(); } catch (IOException e) { throw new RuntimeException("a").with(e); }
        try { b(); } catch (IOException e) { throw new RuntimeException(String.valueOf(e)); }
        try { b(); } catch (IOException e) { Throwable t = e.getCause(); throw new RuntimeException(t); }
        try { b(); } catch (IOException e) { switch (1) { case 1 -> throw new RuntimeException(); default -> { } } }
        try { b(); } finally { throw new RuntimeException(); }
    }

    void b() throws Exception { }
    RuntimeException make(Object... o) { return null; }
}

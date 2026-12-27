package p;
import org.apache.commons.logging.Log;
class Exc { Log log; int e;
  void a() throws Exception {
    try { a(); } catch (NullPointerException e) { e.getMessage(); e.toString(); String s = e.getMessage(); log.error(e); log.error(e.getMessage()); log.error("x" + e); log.warn(e, e); log.info(this.e); log.info((e)); }
    catch (final java.lang.NullPointerException e) { new Object() { void q() { e.getCause(); log.error("" + e.getMessage()); log.error(f(e)); } }; Runnable r = () -> e.getStackTrace(); }
    catch (IllegalStateException | NullPointerException e) { e.getLocalizedMessage(); this.toString(); toString(); try { } catch (Error f) { log.error(e); log.error("a" + f); log.error("a"); } finally { log.error(e); } }
    catch (final Throwable t) { log.error("" + (t)); log.error(new Object[] { t }); log.error(t.getMessage() + "a"); }
    catch (@Deprecated Throwable t) { throw t; } finally { throw new Exception(); }
    try { } finally { try { throw new Exception(); } finally { Runnable r = () -> { throw new Error(); }; } }
    try { } finally { class L { void m() { try { } finally { throw new Error(); } } } }
    try { throw new Error(); } catch (RuntimeException e) { throw e; } finally { a(); }
    log.error("e" + e); }
  Object f(Object o) { return o; }
}

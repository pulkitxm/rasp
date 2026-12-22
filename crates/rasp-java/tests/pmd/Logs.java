package p;

import java.util.logging.Level;
import java.util.logging.Logger;

class Logs {
    private static final Logger LOG = Logger.getLogger("a");
    private org.apache.commons.logging.Log log;
    private org.slf4j.Logger slf;
    private org.apache.logging.log4j.Logger four;
    private String name;
    private static final String CONST = "c";

    void a(String x, int n, Exception e, Object[] all) {
        LOG.info("a");
        LOG.info("a" + x);
        LOG.info("a" + CONST);
        LOG.info("a" + "b");
        LOG.info(x);
        LOG.info(name);
        LOG.info(this.name);
        LOG.info(e.getMessage());
        LOG.fine("a" + n);
        LOG.finest(() -> "a" + n);
        LOG.log(Level.FINE, "a" + n);
        LOG.log(Level.FINE, "a", n);
        LOG.log(Level.FINE, "a {0}", name.length());
        LOG.log(n > 1 ? Level.INFO : Level.FINE, "a" + n);
        LOG.warning(String.format("%s", x));
        LOG.severe("a" + n);
        if (LOG.isLoggable(Level.FINE)) {
            LOG.fine("a" + n);
        }
        if (LOG.isLoggable(Level.FINE)) LOG.finer("a" + n);
        if (LOG.isLoggable(Level.FINER) && n > 1) { LOG.finer("a" + n); }
        if (n > 1) { LOG.finer("a" + n); }
        if (LOG.isLoggable(Level.FINE)) { if (n > 1) { LOG.fine("a" + n); } else { LOG.fine("b" + n); } }
        if (!LOG.isLoggable(Level.FINE)) { return; }
        LOG.fine("a" + n);
        log.debug("a" + n);
        log.trace("a" + n);
        log.fatal("a" + n);
        if (log.isDebugEnabled()) { log.debug("a" + n); }
        if (log.isDebugEnabled()) { log.trace("a" + n); }
        if (log.isTraceEnabled()) { log.debug("a" + n); }
        slf.debug("a {}", n);
        slf.debug("a {}", name.length());
        slf.debug("a {}", all[0]);
        slf.debug("a {}", x == null);
        slf.debug("a {}", (Object) x);
        slf.debug("a {}", new Object());
        slf.debug("a {}", new Object[] {x});
        slf.debug("a {}", name::length);
        slf.debug("a", e);
        slf.debug("a" + n, e);
        slf.debug("a", e.getCause());
        slf.error("a" + n);
        slf.warn("a" + n);
        slf.trace("a" + n);
        slf.info("a" + (n + 1));
        slf.info(-n + "");
        slf.info(x.trim());
        slf.info(getClass());
        slf.info(this.toString());
        slf.info(super.toString());
        slf.info(LOG.getName());
        slf.info("" + Integer.MAX_VALUE);
        slf.info("" + this.CONST);
        slf.info("" + n++);
        slf.info((x));
        four.debug("a" + n);
        four.atDebug().log("a" + n);
        four.log(org.apache.logging.log4j.Level.DEBUG, "a" + n);
        if (slf.isDebugEnabled() || n > 1) slf.debug("a" + n);
        while (slf.isDebugEnabled()) slf.debug("a" + n);
        Object o = slf.isDebugEnabled() ? 1 : slf.make("a" + n);
        getLogger().info("a" + n);
        Logs.LOG.info("a" + n);
        this.slf.info("a" + n);
        slf.info("""
            a""" + n);
        Runnable r = () -> slf.info("a" + n);
        if (slf.isDebugEnabled()) { Runnable q = () -> slf.debug("a" + n); }
        switch (n) { case 1 -> slf.debug("a" + n); default -> { } }
    }

    org.slf4j.Logger getLogger() { return slf; }
}

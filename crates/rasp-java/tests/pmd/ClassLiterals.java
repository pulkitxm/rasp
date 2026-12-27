package a;

import org.slf4j.Logger;
import java.io.*;

class ClassLiterals {
  static Logger log;
  int one;

  void a(String s) {
    log.warn("a {}", ClassLiterals.class);
    log.warn("b {}", int.class);
    log.warn("c {}", String.class);
    log.warn("d {}", String[].class);
    log.warn("e {}", ClassLiterals.class, one);
    log.warn("f {}", s, ClassLiterals.class);
    log.warn("g {}", Unknown.class);
    log.warn("h {}", this);
    log.warn("i {}", ClassLiterals.this);
    log.warn("j {}", java.lang.String.class);
    log.warn("k {}", Inner.class);
    log.warn("k {}" + "b", Inner.class);
    log.warn("k {}" + "b", one);
    log.info("k {}", ClassLiterals.class, s);
    Other.LOG.info("k {}", ClassLiterals.class, s);
    Other.LOG.info("k {}", String.class, s);
    Other.LOG.info("k {}", s);
    synchronized (ClassLiterals.this) {
      Other.LOG.info("k {}", ClassLiterals.class, s);
    }
    Runnable r = new Runnable() {
      public void run() {
        Other.LOG.info("k {}", ClassLiterals.class, s);
        Other.LOG.info("k {}", s);
      }
    };
  }

  static class Inner {}
}

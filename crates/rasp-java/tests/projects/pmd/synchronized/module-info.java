module a.b { requires java.base; uses java.util.concurrent.ExecutorService; provides java.util.concurrent.ExecutorService with a.X; exports a to java.lang.Thread; }

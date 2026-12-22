package a;

import java.io.*;

class StreamArrays {
  FileInputStream[] get() throws IOException { return null; }

  void a(Object b) throws IOException {
    FileInputStream fis[] = null;
    fis = get();
    if (fis != null) {
      b.hashCode();
    }
  }

  void b(Object b) throws IOException {
    FileInputStream[] fis = null;
    fis = get();
    b.hashCode();
  }

  void c(Object b) throws IOException {
    FileInputStream fis[] = null;
    try {
      fis = get();
      b.hashCode();
    } finally {
      if (fis != null) {
        b.wait(fis[0]);
      }
    }
  }
}

class More {
  FileInputStream get() { return null; }
  FileInputStream[] all() { return null; }

  void a(Object b, boolean c) {
    FileInputStream one[] = new FileInputStream[1];
    FileInputStream two[] = all();
    FileInputStream three[] = {get()};
    FileInputStream[] four[] = null;
    FileInputStream five[][] = null;
    FileInputStream six = get(), seven[] = null;
    FileInputStream eight[] = null;
    ByteArrayInputStream nine[] = null;
    Closeable ten[] = null;
    Closeable eleven[];
    b.equals(eight);
    for (FileInputStream twelve[] : new FileInputStream[1][]) {
      b.equals(twelve);
    }
    try {
      eight = all();
    } finally {
      close(eight);
      eight.close();
    }
  }

  void close(Object a) {}
}

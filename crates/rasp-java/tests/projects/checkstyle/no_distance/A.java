class A {
  void a() { int x = 1;
    g(x);
  }
  void b() { int y = 1;
    for (int i = 0; i < 3; i++) {
      g(y);
    }
  }
  void c() { int z = 1;
    if (z > 0) {
      g(z);
    }
  }
  void d() { int v = 1;
    while (true) {
      g(v);
    }
  }
  int e() { int w = 1;
    return w;
  }
  int f(int a) { int u = 1;
    if (a > 0) {
      return u;
    }
    return 2;
  }
  void h() { int t = 1;
    int s = 2;
    g(t);
  }
  void i() { int r = 1;
    g(2);
    g(r);
  }
  void j() { int q = 1;
    try {
      g(q);
    } finally { }
  }
  void k() { int p;
    p = 1;
    g(p);
  }
  void g(int a) { }
}

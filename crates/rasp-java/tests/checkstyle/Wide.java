package a;

class Wide {
  /* 😀 */ class H { int a; }
  /* 😀😀 */ class I { int a; } /* 😀 */ class J { int a; }
  /* é */ class K { int a; }
  String s = "😀"; long l = 1l;
  String t = "😀" + "a	b";
  String u = "😀😀😀" + "\u0009" + "\u03bc";
  /* 😀 */ // TODO x
  /* 😀 */ // =========
  /*	😀 */ long m = 1l;
  /* 😀 */ long n	= 1l;
  /* 😀	*/ long o = 1l;
  void f() {
    if (a) /* 😀 */ a++;
    /* 😀 */ if (a) a++;
    /* 😀 */ switch (a) { case 1: { a++; }
      /* 😀 */ case 2: a++;
    }
    /* 😀 */ try { } catch (E e) { }
    /* 😀 */ a++; a++;
  }
  // 😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀
}
